mod support;

use psb_core::{
    AnalysisFrame, AnalysisSettings, Analyzer, HOP, N_BANDS, RawBands, TraceError, TraceHeader,
    TraceReader, TraceRecord, TraceWriter,
};
use support::{Gen, SR, concat};

fn header() -> TraceHeader {
    TraceHeader {
        sample_rate: SR,
        hop: HOP as u32,
        n_bands: N_BANDS as u16,
    }
}

fn sample_records() -> Vec<TraceRecord> {
    let mut energies = [0.0f32; N_BANDS];
    energies
        .iter_mut()
        .enumerate()
        .for_each(|(i, e)| *e = i as f32 * 0.5);
    vec![
        TraceRecord::Hop(RawBands {
            energies,
            rms: 0.25,
            glitch: false,
        }),
        TraceRecord::TrackChanged {
            title: "starly (Slowed)".into(),
            artist: "LONOWN, riserayss".into(),
        },
        TraceRecord::Paused,
        TraceRecord::Resumed,
        TraceRecord::Hop(RawBands {
            energies: [1e-9; N_BANDS],
            rms: 0.0,
            glitch: true,
        }),
    ]
}

fn write_all(records: &[TraceRecord]) -> Vec<u8> {
    let mut w = TraceWriter::new(Vec::new(), &header()).unwrap();
    for r in records {
        w.write(r).unwrap();
    }
    w.finish().unwrap()
}

fn read_all(bytes: &[u8]) -> Result<(TraceHeader, Vec<TraceRecord>), TraceError> {
    let (mut r, h) = TraceReader::new(bytes)?;
    let mut out = Vec::new();
    while let Some(rec) = r.next_record()? {
        out.push(rec);
    }
    Ok((h, out))
}

#[test]
fn roundtrip_preserves_all_records() {
    let records = sample_records();
    let (h, back) = read_all(&write_all(&records)).unwrap();
    assert_eq!(h, header());
    assert_eq!(back, records);
}

#[test]
fn rejects_bad_magic_and_future_version() {
    let mut bytes = write_all(&[]);
    bytes[0] = b'X';
    assert!(matches!(read_all(&bytes), Err(TraceError::BadMagic)));
    let mut bytes = write_all(&[]);
    bytes[4..6].copy_from_slice(&2u16.to_le_bytes());
    assert!(matches!(
        read_all(&bytes),
        Err(TraceError::UnsupportedVersion(2))
    ));
}

#[test]
fn rejects_unknown_band_count_and_tag() {
    let mut bytes = write_all(&[]);
    bytes[14..16].copy_from_slice(&32u16.to_le_bytes());
    assert!(matches!(
        read_all(&bytes),
        Err(TraceError::BandCountMismatch(32))
    ));
    let mut bytes = write_all(&[]);
    bytes.push(9);
    assert!(matches!(read_all(&bytes), Err(TraceError::BadTag(9))));
}

#[test]
fn truncated_record_is_an_error_not_a_panic() {
    let bytes = write_all(&sample_records());
    for cut in [17, 100, bytes.len() - 1] {
        assert!(
            matches!(read_all(&bytes[..cut]), Err(TraceError::Truncated)),
            "coupure à {cut}"
        );
    }
    assert!(matches!(read_all(&bytes[..10]), Err(TraceError::Truncated)));
}

#[test]
fn replaying_a_trace_reproduces_frames() {
    let g = Gen::new(SR);
    let x = concat(vec![
        g.edm_verse(15.0),
        g.edm_breakdown(10.0),
        g.edm_drop(15.0),
    ]);
    let change_at = 25 * SR as usize;

    let mut live = Analyzer::new(SR, AnalysisSettings::default());
    let mut frames: Vec<AnalysisFrame> = Vec::new();
    let mut w = TraceWriter::new(Vec::new(), &header()).unwrap();
    for (i, chunk) in x.chunks(480).enumerate() {
        if i * 480 == change_at {
            live.on_track_changed();
            w.write(&TraceRecord::TrackChanged {
                title: "B".into(),
                artist: "x".into(),
            })
            .unwrap();
        }
        live.push_samples(chunk, |raw, f| {
            w.write(&TraceRecord::Hop(raw.clone())).unwrap();
            frames.push(f.clone());
        });
    }
    let bytes = w.finish().unwrap();

    let (mut r, h) = TraceReader::new(&bytes[..]).unwrap();
    let mut replay = Analyzer::new(h.sample_rate, AnalysisSettings::default());
    let mut replayed = Vec::new();
    while let Some(rec) = r.next_record().unwrap() {
        match rec {
            TraceRecord::Hop(raw) => replayed.push(replay.process_raw(&raw)),
            TraceRecord::TrackChanged { .. } => replay.on_track_changed(),
            TraceRecord::Paused | TraceRecord::Resumed => {}
        }
    }
    assert!(replayed == frames);
}

#[test]
fn rate_is_about_25_kb_per_second() {
    let x = Gen::new(SR).edm_verse(10.0);
    let mut a = Analyzer::new(SR, AnalysisSettings::default());
    let mut w = TraceWriter::new(Vec::new(), &header()).unwrap();
    a.push_samples(&x, |raw, _| {
        w.write(&TraceRecord::Hop(raw.clone())).unwrap()
    });
    let len = w.finish().unwrap().len();
    assert!((230_000..=260_000).contains(&len), "{len} octets");
}

#[test]
fn rejects_zero_sample_rate_and_foreign_hop() {
    for h in [
        TraceHeader {
            sample_rate: 0,
            ..header()
        },
        TraceHeader {
            hop: 256,
            ..header()
        },
    ] {
        let bytes = TraceWriter::new(Vec::new(), &h).unwrap().finish().unwrap();
        assert!(
            matches!(read_all(&bytes), Err(TraceError::BadHeader)),
            "{h:?}"
        );
    }
}
