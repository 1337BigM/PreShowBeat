#[path = "support/fake.rs"]
mod fake;
#[path = "../../psb-core/tests/support/mod.rs"]
mod support;

use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use fake::{FakeBackend, FakeMedia, SharedBuf};
use psb_audio::{CaptureFormat, CaptureStatus, MediaEvent, MediaEvents, SourceId};
use psb_core::{AnalysisFrame, AnalysisSettings, Analyzer, TraceReader, TraceRecord};
use psb_engine::{EngineConfig, EngineEvent, start};
use support::{Gen, SR, concat};

const STEREO_48K: CaptureFormat = CaptureFormat {
    sample_rate: 48_000,
    channels: 2,
};

fn stereo(mono: &[f32]) -> Vec<f32> {
    mono.iter().flat_map(|&s| [s, s]).collect()
}

fn config(trace: Option<SharedBuf>) -> EngineConfig {
    EngineConfig {
        source: SourceId::App {
            exe: "Fake.exe".into(),
        },
        settings: AnalysisSettings::default(),
        trace: trace.map(|t| Box::new(t) as Box<dyn std::io::Write + Send>),
    }
}

/// Lance le moteur jusqu'à la fin de la fausse capture ; renvoie les trames.
fn run_engine(
    backend: FakeBackend,
    media: Option<FakeMedia>,
    trace: Option<SharedBuf>,
) -> Vec<AnalysisFrame> {
    let done = backend.done.clone();
    let frames = Arc::new(Mutex::new(Vec::new()));
    let sink = frames.clone();
    let engine = start(
        Box::new(backend),
        media.map(|m| Box::new(m) as Box<dyn MediaEvents>),
        config(trace),
        Box::new(move |e| {
            if let EngineEvent::Frame(f) = e {
                sink.lock().unwrap().push(f);
            }
        }),
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    while !done.load(Ordering::Relaxed) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        engine.dropped_blocks(),
        0,
        "blocs perdus : résultat non fiable"
    );
    engine.stop().unwrap();
    Arc::try_unwrap(frames).ok().unwrap().into_inner().unwrap()
}

fn drops(frames: &[AnalysisFrame]) -> Vec<f32> {
    frames
        .iter()
        .filter_map(|f| f.drop.map(|d| d.t_ms as f32 / 1000.0))
        .collect()
}

#[test]
fn fake_capture_of_classic_scenario_yields_one_drop() {
    let f = run_engine(
        FakeBackend::new(STEREO_48K, stereo(&Gen::new(SR).classic())),
        None,
        None,
    );
    let d = drops(&f);
    assert_eq!(d.len(), 1, "{d:?}");
    assert!((d[0] - 28.0).abs() <= 1.5, "{d:?}");
}

#[test]
fn media_track_change_reaches_the_analyzer() {
    let g = Gen::new(SR);
    let x = concat(vec![
        g.edm_verse(15.0),
        g.edm_breakdown(10.0),
        g.edm_drop(15.0),
    ]);
    let media = FakeMedia::default();
    let change = MediaEvent::TrackChanged {
        app_id: "Fake".into(),
        title: "B".into(),
        artist: "x".into(),
    };
    let backend = FakeBackend::new(STEREO_48K, stereo(&x)).media_at(25.0, change, &media);
    assert_eq!(
        drops(&run_engine(backend, Some(media), None)),
        Vec::<f32>::new()
    );
}

#[test]
fn recorded_trace_replays_to_identical_frames() {
    let g = Gen::new(SR);
    let x = concat(vec![
        g.edm_verse(15.0),
        g.edm_breakdown(10.0),
        g.edm_drop(15.0),
    ]);
    let media = FakeMedia::default();
    let change = MediaEvent::TrackChanged {
        app_id: "Fake".into(),
        title: "Loop".into(),
        artist: "Jerri".into(),
    };
    let backend = FakeBackend::new(STEREO_48K, stereo(&x)).media_at(25.0, change, &media);
    let buf = SharedBuf::default();
    let live = run_engine(backend, Some(media), Some(buf.clone()));

    let bytes = buf.0.lock().unwrap().clone();
    let (mut r, h) = TraceReader::new(&bytes[..]).unwrap();
    assert_eq!(h.sample_rate, 48_000);
    let mut a = Analyzer::new(h.sample_rate, AnalysisSettings::default());
    let mut replayed = Vec::new();
    let mut titles = Vec::new();
    while let Some(rec) = r.next_record().unwrap() {
        match rec {
            TraceRecord::Hop(raw) => replayed.push(a.process_raw(&raw)),
            TraceRecord::TrackChanged { title, .. } => {
                a.on_track_changed();
                titles.push(title);
            }
            _ => {}
        }
    }
    assert_eq!(titles, vec!["Loop".to_string()]);
    assert!(
        replayed == live,
        "{} trames rejouées, {} en direct",
        replayed.len(),
        live.len()
    );
}

#[test]
fn stop_flushes_trace_and_joins() {
    let buf = SharedBuf::default();
    run_engine(
        FakeBackend::new(STEREO_48K, stereo(&Gen::new(SR).edm_verse(3.0))),
        None,
        Some(buf.clone()),
    );
    let bytes = buf.0.lock().unwrap().clone();
    let (mut r, _) = TraceReader::new(&bytes[..]).unwrap();
    let mut hops = 0;
    while let Some(rec) = r.next_record().unwrap() {
        if matches!(rec, TraceRecord::Hop(_)) {
            hops += 1;
        }
    }
    assert!(hops > 250, "{hops} sauts");
}

// Review Focus 5
#[test]
fn uses_the_real_capture_format() {
    let g = Gen::new(44_100);
    let format = CaptureFormat {
        sample_rate: 44_100,
        channels: 1,
    };
    let backend = FakeBackend::new(format, g.classic());
    let buf = SharedBuf::default();
    let done = backend.done.clone();
    let frames = Arc::new(Mutex::new(Vec::new()));
    let sink = frames.clone();
    let engine = start(
        Box::new(backend),
        None,
        config(Some(buf.clone())),
        Box::new(move |e| {
            if let EngineEvent::Frame(f) = e {
                sink.lock().unwrap().push(f);
            }
        }),
    )
    .unwrap();
    assert_eq!(engine.format(), format);
    while !done.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(5));
    }
    engine.stop().unwrap();
    let bytes = buf.0.lock().unwrap().clone();
    assert_eq!(TraceReader::new(&bytes[..]).unwrap().1.sample_rate, 44_100);
    let d = drops(&frames.lock().unwrap());
    assert_eq!(d.len(), 1, "{d:?}");
    assert!((d[0] - 28.0).abs() <= 1.5, "{d:?}");
}

#[test]
fn full_queue_drops_blocks_without_blocking_capture() {
    // Consommateur volontairement lent, capture sans cadence : la capture ne doit pas attendre.
    let backend = FakeBackend::new(STEREO_48K, stereo(&Gen::new(SR).edm_verse(100.0))).unpaced();
    let done = backend.done.clone();
    let engine = start(
        Box::new(backend),
        None,
        config(None),
        Box::new(|_| std::thread::sleep(Duration::from_millis(2))),
    )
    .unwrap();
    let t0 = Instant::now();
    while !done.load(Ordering::Relaxed) {
        assert!(
            t0.elapsed() < Duration::from_secs(5),
            "la capture est bloquée"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(engine.dropped_blocks() > 0);
    engine.stop().unwrap();
}

#[test]
fn status_never_blocks_capture_even_with_a_full_queue() {
    // Analyse bloquée dès le premier événement, file pleine : le statut final et les
    // discontinuités ne doivent pas bloquer la capture, et le statut doit arriver ensuite.
    let backend = FakeBackend::new(STEREO_48K, stereo(&Gen::new(SR).edm_verse(20.0)))
        .unpaced()
        .then(3, CaptureStatus::SourceLost);
    let done = backend.done.clone();
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let statuses = Arc::new(Mutex::new(Vec::new()));
    let (g, seen) = (gate.clone(), statuses.clone());
    let engine = start(
        Box::new(backend),
        None,
        config(None),
        Box::new(move |e| {
            let (open, cv) = &*g;
            drop(cv.wait_while(open.lock().unwrap(), |o| !*o).unwrap());
            if let EngineEvent::Capture(s) = e {
                seen.lock().unwrap().push(s);
            }
        }),
    )
    .unwrap();
    let t0 = Instant::now();
    while !done.load(Ordering::Relaxed) {
        assert!(
            t0.elapsed() < Duration::from_secs(5),
            "la capture est bloquée"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(engine.dropped_blocks() > 0, "la file aurait dû déborder");
    assert_eq!(engine.discontinuities(), 3);
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    engine.stop().unwrap();
    assert_eq!(
        *statuses.lock().unwrap(),
        [CaptureStatus::Running, CaptureStatus::SourceLost]
    );
}

#[test]
fn settings_can_change_while_running() {
    let backend = FakeBackend::new(STEREO_48K, stereo(&Gen::new(SR).edm_verse(2.0)));
    let done = backend.done.clone();
    let engine = start(Box::new(backend), None, config(None), Box::new(|_| {})).unwrap();
    engine.set_settings(AnalysisSettings {
        sensitivity: 1.0,
        ..Default::default()
    });
    while !done.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(5));
    }
    engine.stop().unwrap();
}
