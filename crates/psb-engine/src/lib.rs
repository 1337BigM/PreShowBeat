//! Orchestration PreShowBeat : capture → analyse → trace, dans un thread dédié.
//!
//! Réutilisée par `psb-dev` et par l'application. Le thread de capture ne fait que
//! copier les blocs dans une file bornée et poster ses statuts dans un canal dédié non
//! borné : il n'est jamais bloqué par l'analyse.

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::JoinHandle;

use crossbeam_channel::{Receiver, Sender, TrySendError, bounded, select, unbounded};
use psb_audio::{
    AudioBackend, AudioError, AudioSink, CaptureFormat, CaptureStatus, MediaEvent, MediaEvents,
    SourceId,
};
use psb_core::{
    AnalysisFrame, AnalysisSettings, Analyzer, HOP, N_BANDS, TraceHeader, TraceRecord, TraceWriter,
    downmix_interleaved,
};

/// Capacité de la file capture → analyse (blocs d'environ 10 ms).
const QUEUE_CAPACITY: usize = 256;

pub struct EngineConfig {
    pub source: SourceId,
    pub settings: AnalysisSettings,
    /// Destination d'une trace d'analyse (enregistrement J2b), facultative.
    pub trace: Option<Box<dyn Write + Send>>,
}

#[derive(Clone, Debug)]
pub enum EngineEvent {
    Frame(AnalysisFrame),
    Capture(CaptureStatus),
    Media(MediaEvent),
}

#[derive(thiserror::Error, Debug)]
pub enum EngineError {
    #[error(transparent)]
    Audio(#[from] AudioError),
    #[error("écriture de la trace : {0}")]
    Io(#[from] std::io::Error),
    #[error("le thread d'analyse s'est arrêté anormalement")]
    ThreadPanicked,
}

enum Input {
    Samples(Vec<f32>),
    Media(MediaEvent),
    Settings(AnalysisSettings),
    Stop,
}

struct QueueSink {
    tx: Sender<Input>,
    /// Statuts : rares, non borné, donc jamais bloquant même si la file audio est pleine.
    status_tx: Sender<CaptureStatus>,
    dropped: Arc<AtomicU64>,
    discontinuities: Arc<AtomicU64>,
}

impl AudioSink for QueueSink {
    fn on_samples(&mut self, interleaved: &[f32]) {
        match self.tx.try_send(Input::Samples(interleaved.to_vec())) {
            Ok(()) | Err(TrySendError::Disconnected(_)) => {}
            Err(TrySendError::Full(_)) => {
                let n = self.dropped.fetch_add(1, Ordering::Relaxed) + 1;
                if n.is_power_of_two() {
                    tracing::warn!("analyse en retard : {n} blocs audio perdus");
                }
            }
        }
    }
    fn on_status(&mut self, status: CaptureStatus) {
        let _ = self.status_tx.send(status);
    }
    fn on_discontinuity(&mut self) {
        let n = self.discontinuities.fetch_add(1, Ordering::Relaxed) + 1;
        if n.is_power_of_two() {
            tracing::warn!("capture discontinue : {n} trous signalés par le système");
        }
    }
}

pub struct EngineHandle {
    tx: Sender<Input>,
    thread: Option<JoinHandle<Result<(), EngineError>>>,
    backend: Box<dyn AudioBackend>,
    media: Option<Box<dyn MediaEvents>>,
    format: CaptureFormat,
    dropped: Arc<AtomicU64>,
    discontinuities: Arc<AtomicU64>,
}

impl EngineHandle {
    pub fn format(&self) -> CaptureFormat {
        self.format
    }

    /// Appliqués au saut d'analyse suivant, sans remise à zéro.
    pub fn set_settings(&self, s: AnalysisSettings) {
        let _ = self.tx.send(Input::Settings(s));
    }

    /// Blocs audio perdus faute de place dans la file (analyse en retard).
    pub fn dropped_blocks(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Trous dans le flux capturé signalés par le système (hors premier paquet).
    pub fn discontinuities(&self) -> u64 {
        self.discontinuities.load(Ordering::Relaxed)
    }

    /// Arrête capture et suivi média, traite la file restante, écrit la trace, joint le thread.
    pub fn stop(mut self) -> Result<(), EngineError> {
        self.backend.stop();
        if let Some(m) = self.media.as_mut() {
            m.unsubscribe();
        }
        let _ = self.tx.send(Input::Stop);
        match self.thread.take().map(|t| t.join()) {
            Some(Ok(r)) => r,
            Some(Err(_)) => Err(EngineError::ThreadPanicked),
            None => Ok(()),
        }
    }
}

pub fn start(
    mut backend: Box<dyn AudioBackend>,
    mut media: Option<Box<dyn MediaEvents>>,
    cfg: EngineConfig,
    on_event: Box<dyn FnMut(EngineEvent) + Send>,
) -> Result<EngineHandle, EngineError> {
    let (tx, rx) = bounded(QUEUE_CAPACITY);
    let (status_tx, status_rx) = unbounded();
    let dropped = Arc::new(AtomicU64::new(0));
    let discontinuities = Arc::new(AtomicU64::new(0));
    let format = backend.start(
        &cfg.source,
        Box::new(QueueSink {
            tx: tx.clone(),
            status_tx,
            dropped: dropped.clone(),
            discontinuities: discontinuities.clone(),
        }),
    )?;

    if let Some(m) = media.as_mut() {
        let target = match &cfg.source {
            SourceId::App { exe } => Some(exe.clone()),
            SourceId::System { .. } => None,
        };
        let media_tx = tx.clone();
        if let Err(e) = m.subscribe(
            target,
            Box::new(move |ev| {
                let _ = media_tx.send(Input::Media(ev));
            }),
        ) {
            // Sans suivi des morceaux, la détection reste purement audio.
            tracing::warn!("suivi des morceaux indisponible : {e}");
        }
    }

    let trace = match cfg.trace {
        Some(w) => Some(TraceWriter::new(
            w,
            &TraceHeader {
                sample_rate: format.sample_rate,
                hop: HOP as u32,
                n_bands: N_BANDS as u16,
            },
        )?),
        None => None,
    };
    let settings = cfg.settings;
    let thread = std::thread::Builder::new()
        .name("psb-analysis".into())
        .spawn(move || analysis_loop(rx, status_rx, format, settings, trace, on_event))?;

    Ok(EngineHandle {
        tx,
        thread: Some(thread),
        backend,
        media,
        format,
        dropped,
        discontinuities,
    })
}

fn analysis_loop(
    rx: Receiver<Input>,
    status_rx: Receiver<CaptureStatus>,
    format: CaptureFormat,
    settings: AnalysisSettings,
    mut trace: Option<TraceWriter<Box<dyn Write + Send>>>,
    mut on_event: Box<dyn FnMut(EngineEvent) + Send>,
) -> Result<(), EngineError> {
    let mut analyzer = Analyzer::new(format.sample_rate, settings);
    let mut mono = Vec::new();
    let mut trace_error: Option<std::io::Error> = None;
    // Écrit dans la trace ; à la première erreur, l'enregistrement s'arrête mais l'analyse continue.
    let record = |trace: &mut Option<TraceWriter<Box<dyn Write + Send>>>,
                  rec: &TraceRecord,
                  err: &mut Option<std::io::Error>| {
        if let Some(w) = trace.as_mut()
            && let Err(e) = w.write(rec)
        {
            tracing::warn!("enregistrement de trace interrompu : {e}");
            *err = Some(e);
            *trace = None;
        }
    };
    loop {
        let input = select! {
            recv(status_rx) -> s => match s {
                Ok(s) => {
                    on_event(EngineEvent::Capture(s));
                    continue;
                }
                // Capture arrêtée : il ne reste que la file principale.
                Err(_) => match rx.recv() {
                    Ok(i) => i,
                    Err(_) => break,
                },
            },
            recv(rx) -> i => match i {
                Ok(i) => i,
                Err(_) => break,
            },
        };
        match input {
            Input::Samples(block) => {
                mono.clear();
                downmix_interleaved(&block, format.channels, &mut mono);
                analyzer.push_samples(&mono, |raw, frame| {
                    record(&mut trace, &TraceRecord::Hop(raw.clone()), &mut trace_error);
                    on_event(EngineEvent::Frame(frame.clone()));
                });
            }
            Input::Media(ev) => {
                let rec = match &ev {
                    MediaEvent::TrackChanged { title, artist, .. } => {
                        analyzer.on_track_changed();
                        TraceRecord::TrackChanged {
                            title: title.clone(),
                            artist: artist.clone(),
                        }
                    }
                    MediaEvent::PlaybackPaused => TraceRecord::Paused,
                    MediaEvent::PlaybackResumed => TraceRecord::Resumed,
                };
                record(&mut trace, &rec, &mut trace_error);
                on_event(EngineEvent::Media(ev));
            }
            Input::Settings(s) => analyzer.set_settings(s),
            Input::Stop => {
                // Statuts postés juste avant l'arrêt.
                for s in status_rx.try_iter() {
                    on_event(EngineEvent::Capture(s));
                }
                break;
            }
        }
    }
    if let Some(w) = trace {
        w.finish()?.flush()?;
    }
    match trace_error {
        Some(e) => Err(EngineError::Io(e)),
        None => Ok(()),
    }
}
