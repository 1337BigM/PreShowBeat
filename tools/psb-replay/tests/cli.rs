#[path = "../../../crates/psb-core/tests/support/mod.rs"]
mod support;

use std::path::PathBuf;
use std::process::Command;

use psb_core::{AnalysisSettings, Analyzer, HOP, N_BANDS, TraceHeader, TraceRecord, TraceWriter};
use support::{Gen, SR, concat};

fn temp_path(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("psb-replay-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn replay(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_psb-replay"))
        .args(args)
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.code().unwrap_or(-1), text)
}

fn reference_file() -> String {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/psb-core/tests/reference-tracks.toml"
    )
    .to_string()
}

#[test]
fn wav_input_reports_the_drop() {
    let path = temp_path("classic.wav");
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: SR,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut w = hound::WavWriter::create(&path, spec).unwrap();
    for s in Gen::new(SR).classic() {
        w.write_sample(s).unwrap();
        w.write_sample(s).unwrap();
    }
    w.finalize().unwrap();
    let csv = temp_path("classic.csv");
    let (code, text) = replay(&[path.to_str().unwrap(), "--csv", csv.to_str().unwrap()]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("drop  t=00:2"), "{text}");
    let csv_text = std::fs::read_to_string(&csv).unwrap();
    assert!(csv_text.starts_with("t_ms,bass,mid,high,energy,beat,state,drop_intensity\n"));
    assert!(csv_text.lines().count() > 3000);
}

fn write_trace(name: &str, title: &str, artist: &str, samples: &[f32]) -> PathBuf {
    let path = temp_path(name);
    let file = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
    let header = TraceHeader {
        sample_rate: SR,
        hop: HOP as u32,
        n_bands: N_BANDS as u16,
    };
    let mut w = TraceWriter::new(file, &header).unwrap();
    // Un peu de silence avant le morceau, comme une vraie capture.
    let mut a = Analyzer::new(SR, AnalysisSettings::default());
    a.push_samples(&Gen::new(SR).silence(2.0), |raw, _| {
        w.write(&TraceRecord::Hop(raw.clone())).unwrap()
    });
    w.write(&TraceRecord::TrackChanged {
        title: title.into(),
        artist: artist.into(),
    })
    .unwrap();
    a.push_samples(samples, |raw, _| {
        w.write(&TraceRecord::Hop(raw.clone())).unwrap()
    });
    w.finish().unwrap();
    path
}

#[test]
fn trace_with_expected_drop_passes() {
    let g = Gen::new(SR);
    // Drop vers 0:39, comme « Loop » de Jerri.
    let x = concat(vec![
        g.edm_verse(31.0),
        g.edm_breakdown(8.0),
        g.edm_drop(10.0),
    ]);
    let path = write_trace("loop.psbtrace", "LOOP", "Jerri", &x);
    let (code, text) = replay(&[path.to_str().unwrap(), "--expect", &reference_file()]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("OK"), "{text}");
}

#[test]
fn trace_with_misplaced_drop_fails() {
    let path = write_trace(
        "loop-bad.psbtrace",
        "Loop",
        "Jerri",
        &Gen::new(SR).classic(),
    );
    let (code, text) = replay(&[path.to_str().unwrap(), "--expect", &reference_file()]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("MANQUÉ"), "{text}");
}

#[test]
fn expect_with_no_reference_track_fails() {
    let path = write_trace(
        "unknown.psbtrace",
        "Inconnu",
        "Personne",
        &Gen::new(SR).classic(),
    );
    let (code, text) = replay(&[path.to_str().unwrap(), "--expect", &reference_file()]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("aucun morceau de référence"), "{text}");
}

#[test]
fn expect_requires_a_trace() {
    let path = temp_path("tiny.wav");
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: SR,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(&path, spec).unwrap();
    for _ in 0..4800 {
        w.write_sample(0i16).unwrap();
    }
    w.finalize().unwrap();
    let (code, text) = replay(&[path.to_str().unwrap(), "--expect", &reference_file()]);
    assert_eq!(code, 2, "{text}");
}
