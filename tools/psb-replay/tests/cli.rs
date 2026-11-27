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

fn write_wav(name: &str, mono: &[f32]) -> PathBuf {
    let path = temp_path(name);
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: SR,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut w = hound::WavWriter::create(&path, spec).unwrap();
    for &s in mono {
        w.write_sample(s).unwrap();
    }
    w.finalize().unwrap();
    path
}

fn drop_lines(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| l.starts_with("drop"))
        .map(str::to_string)
        .collect()
}

#[test]
fn write_trace_from_wav_replays_identically() {
    let wav = write_wav("wt.wav", &Gen::new(SR).classic());
    let out = temp_path("wt.psbtrace");
    let (code, text) = replay(&[
        wav.to_str().unwrap(),
        "--write-trace",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{text}");
    let (_, from_wav) = replay(&[wav.to_str().unwrap()]);
    let (code, from_trace) = replay(&[out.to_str().unwrap()]);
    assert_eq!(code, 0, "{from_trace}");
    assert!(!drop_lines(&from_wav).is_empty());
    assert_eq!(drop_lines(&from_wav), drop_lines(&from_trace));
}

#[test]
fn write_trace_can_be_truncated() {
    // Le scénario classique place son drop après 20 s : coupé à 10 s, il disparaît.
    let wav = write_wav("cut.wav", &Gen::new(SR).classic());
    let full = temp_path("cut-full.psbtrace");
    let cut = temp_path("cut-10s.psbtrace");
    let w = wav.to_str().unwrap();
    assert_eq!(replay(&[w, "--write-trace", full.to_str().unwrap()]).0, 0);
    let (code, text) = replay(&[
        w,
        "--write-trace",
        cut.to_str().unwrap(),
        "--max-seconds",
        "10",
    ]);
    assert_eq!(code, 0, "{text}");
    let len = |p: &PathBuf| std::fs::metadata(p).unwrap().len();
    assert!(
        len(&cut) * 2 < len(&full),
        "{} vs {}",
        len(&cut),
        len(&full)
    );
    let (_, from_full) = replay(&[full.to_str().unwrap()]);
    let (_, from_cut) = replay(&[cut.to_str().unwrap()]);
    assert!(!drop_lines(&from_full).is_empty());
    assert!(drop_lines(&from_cut).is_empty(), "{from_cut}");
}

#[test]
fn write_trace_can_mark_the_track_start() {
    let g = Gen::new(SR);
    let wav = write_wav(
        "loop.wav",
        &concat(vec![
            g.edm_verse(31.0),
            g.edm_breakdown(8.0),
            g.edm_drop(10.0),
        ]),
    );
    let out = temp_path("loop-marked.psbtrace");
    let (code, text) = replay(&[
        wav.to_str().unwrap(),
        "--write-trace",
        out.to_str().unwrap(),
        "--track",
        "Loop|Jerri",
    ]);
    assert_eq!(code, 0, "{text}");
    let (code, text) = replay(&[out.to_str().unwrap(), "--expect", &reference_file()]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("OK"), "{text}");
}

#[test]
fn sweep_reports_every_combination_and_a_best() {
    let g = Gen::new(SR);
    let loop_trace = write_trace(
        "sweep-loop.psbtrace",
        "Loop",
        "Jerri",
        &concat(vec![
            g.edm_verse(31.0),
            g.edm_breakdown(8.0),
            g.edm_drop(10.0),
        ]),
    );
    let am_trace = write_trace(
        "sweep-3am.psbtrace",
        "3am",
        "Łaszewo",
        &concat(vec![
            g.edm_verse(21.0),
            g.edm_breakdown(8.0),
            g.edm_drop(10.0),
        ]),
    );
    let (code, text) = replay(&[
        loop_trace.to_str().unwrap(),
        am_trace.to_str().unwrap(),
        "--expect",
        &reference_file(),
        "--sweep",
    ]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(
        text.lines().filter(|l| l.starts_with("dt=")).count(),
        33,
        "{text}"
    );
    assert!(text.contains("majeurs 2/2"), "{text}");
    assert!(text.lines().any(|l| l.starts_with("meilleure :")), "{text}");
}

#[test]
fn sweep_requires_expectations() {
    let wav = write_wav("tiny-sweep.wav", &Gen::new(SR).silence(0.2));
    assert_eq!(replay(&[wav.to_str().unwrap(), "--sweep"]).0, 2);
}
