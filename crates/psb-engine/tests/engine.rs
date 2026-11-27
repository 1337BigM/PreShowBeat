#[path = "support/fake.rs"]
mod fake;
#[path = "../../psb-core/tests/support/mod.rs"]
mod support;

use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use fake::{FakeBackend, FakeMedia, SharedBuf};
use psb_audio::{AudioError, CaptureFormat, CaptureStatus, MediaEvent, MediaEvents, SourceId};
use psb_core::{AnalysisFrame, AnalysisSettings, Analyzer, TraceReader, TraceRecord};
use psb_engine::{EngineConfig, EngineError, EngineEvent, EngineWarning, start};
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

/// Portillon : bloque le rappel du moteur à la première trame tant qu'il est fermé.
#[derive(Clone, Default)]
struct Gate(Arc<(Mutex<bool>, Condvar)>);

impl Gate {
    fn wait(&self) {
        let (open, cv) = &*self.0;
        drop(cv.wait_while(open.lock().unwrap(), |o| !*o).unwrap());
    }
    fn open(&self) {
        *self.0.0.lock().unwrap() = true;
        self.0.1.notify_all();
    }
}

type Events = Arc<Mutex<Vec<EngineEvent>>>;

/// Rappel qui enregistre tous les événements et bloque à la première trame.
fn gated(gate: &Gate, events: &Events) -> Box<dyn FnMut(EngineEvent) + Send> {
    let (g, ev) = (gate.clone(), events.clone());
    Box::new(move |e| {
        if matches!(e, EngineEvent::Frame(_)) {
            g.wait();
        }
        ev.lock().unwrap().push(e);
    })
}

fn warnings(events: &Events) -> Vec<EngineWarning> {
    events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            EngineEvent::Warning(w) => Some(w.clone()),
            _ => None,
        })
        .collect()
}

fn wait_done(done: &std::sync::atomic::AtomicBool) {
    let t0 = Instant::now();
    while !done.load(Ordering::Relaxed) {
        assert!(
            t0.elapsed() < Duration::from_secs(30),
            "capture non terminée"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn set_settings_never_blocks_with_a_full_queue() {
    let backend = FakeBackend::new(STEREO_48K, stereo(&Gen::new(SR).edm_verse(20.0))).unpaced();
    let done = backend.done.clone();
    let (gate, events) = (Gate::default(), Events::default());
    let engine = start(Box::new(backend), None, config(None), gated(&gate, &events)).unwrap();
    wait_done(&done);
    assert!(engine.dropped_blocks() > 0, "la file aurait dû déborder");
    // Chien de garde : si set_settings bloque, on rouvre après 2 s pour ne pas pendre.
    let watchdog = {
        let g = gate.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            g.open();
        })
    };
    let t0 = Instant::now();
    for i in 0..1000 {
        engine.set_settings(AnalysisSettings {
            sensitivity: (i % 10) as f32 / 10.0,
            ..Default::default()
        });
    }
    let elapsed = t0.elapsed();
    gate.open();
    engine.stop().unwrap();
    watchdog.join().unwrap();
    assert!(
        elapsed < Duration::from_secs(1),
        "set_settings a bloqué {elapsed:?}"
    );
}

#[test]
fn queue_overflow_is_reported_as_events() {
    let backend = FakeBackend::new(STEREO_48K, stereo(&Gen::new(SR).edm_verse(20.0))).unpaced();
    let done = backend.done.clone();
    let (gate, events) = (Gate::default(), Events::default());
    let engine = start(Box::new(backend), None, config(None), gated(&gate, &events)).unwrap();
    wait_done(&done);
    let lost = engine.dropped_blocks();
    gate.open();
    engine.stop().unwrap();
    let totals: Vec<u64> = warnings(&events)
        .into_iter()
        .filter_map(|w| match w {
            EngineWarning::BlocksDropped { total } => Some(total),
            _ => None,
        })
        .collect();
    assert_eq!(totals.first(), Some(&1), "{totals:?}");
    assert!(totals.windows(2).all(|w| w[1] == 2 * w[0]), "{totals:?}");
    assert!(
        *totals.last().unwrap() <= lost,
        "{totals:?} pour {lost} pertes"
    );
}

#[test]
fn discontinuities_are_reported_as_events() {
    let backend = FakeBackend::new(STEREO_48K, stereo(&Gen::new(SR).edm_verse(1.0)))
        .then(5, CaptureStatus::Running);
    let done = backend.done.clone();
    let (gate, events) = (Gate::default(), Events::default());
    gate.open();
    let engine = start(Box::new(backend), None, config(None), gated(&gate, &events)).unwrap();
    wait_done(&done);
    assert_eq!(engine.discontinuities(), 5);
    engine.stop().unwrap();
    assert_eq!(
        warnings(&events),
        [1, 2, 4].map(|total| EngineWarning::Discontinuities { total })
    );
}

/// Suivi des morceaux qui échoue à l'abonnement.
struct FailingMedia;

impl MediaEvents for FailingMedia {
    fn subscribe(
        &mut self,
        _target_exe: Option<String>,
        _sink: Box<dyn FnMut(MediaEvent) + Send>,
    ) -> Result<(), AudioError> {
        Err(AudioError::Os("x".into()))
    }
    fn unsubscribe(&mut self) {}
}

#[test]
fn media_subscribe_failure_is_an_event() {
    let backend = FakeBackend::new(STEREO_48K, stereo(&Gen::new(SR).classic()));
    let done = backend.done.clone();
    let (gate, events) = (Gate::default(), Events::default());
    gate.open();
    let engine = start(
        Box::new(backend),
        Some(Box::new(FailingMedia)),
        config(None),
        gated(&gate, &events),
    )
    .unwrap();
    wait_done(&done);
    engine.stop().unwrap();
    let w = warnings(&events);
    assert!(
        matches!(w.as_slice(), [EngineWarning::MediaUnavailable(_)]),
        "{w:?}"
    );
    let frames: Vec<AnalysisFrame> = events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            EngineEvent::Frame(f) => Some(f.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(drops(&frames).len(), 1);
}

/// Écrivain qui échoue au-delà de `limit` octets.
struct FailAfter {
    written: usize,
    limit: usize,
}

impl std::io::Write for FailAfter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.written + buf.len() > self.limit {
            return Err(std::io::Error::other("disque plein"));
        }
        self.written += buf.len();
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn trace_write_failure_is_an_event() {
    let backend = FakeBackend::new(STEREO_48K, stereo(&Gen::new(SR).edm_verse(3.0)));
    let done = backend.done.clone();
    let (gate, events) = (Gate::default(), Events::default());
    gate.open();
    let mut cfg = config(None);
    cfg.trace = Some(Box::new(FailAfter {
        written: 0,
        limit: 1024,
    }));
    let engine = start(Box::new(backend), None, cfg, gated(&gate, &events)).unwrap();
    wait_done(&done);
    let result = engine.stop();
    assert!(matches!(result, Err(EngineError::Io(_))), "{result:?}");
    let w = warnings(&events);
    assert!(
        matches!(w.as_slice(), [EngineWarning::TraceInterrupted(_)]),
        "{w:?}"
    );
    let frames = events
        .lock()
        .unwrap()
        .iter()
        .filter(|e| matches!(e, EngineEvent::Frame(_)))
        .count();
    assert!(frames > 250, "{frames} trames");
}
