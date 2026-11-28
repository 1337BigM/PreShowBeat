//! Fausse capture et fausses sessions média pour tester le moteur sans matériel.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use psb_audio::{
    AudioBackend, AudioError, AudioSink, CaptureFormat, CaptureStatus, MediaEvent, MediaEvents,
    SourceId, SourceInfo,
};

type MediaSink = Arc<Mutex<Option<Box<dyn FnMut(MediaEvent) + Send>>>>;

/// Sessions média factices : les événements sont émis par le `FakeBackend`,
/// au bon instant du flux audio.
#[derive(Clone, Default)]
pub struct FakeMedia {
    sink: MediaSink,
}

impl MediaEvents for FakeMedia {
    fn subscribe(
        &mut self,
        _target_exe: Option<String>,
        sink: Box<dyn FnMut(MediaEvent) + Send>,
    ) -> Result<(), AudioError> {
        *self.sink.lock().unwrap() = Some(sink);
        Ok(())
    }
    fn unsubscribe(&mut self) {
        *self.sink.lock().unwrap() = None;
    }
}

/// Capture factice : pousse `samples` (entrelacés) par blocs de 480 trames.
pub struct FakeBackend {
    format: CaptureFormat,
    samples: Arc<Vec<f32>>,
    media_at: Vec<(f32, MediaEvent, FakeMedia)>,
    /// Durée minimale par bloc (cadence) ; `None` = aussi vite que possible.
    pace: Option<Duration>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// Statuts et discontinuités signalés après le dernier bloc.
    tail_statuses: Vec<CaptureStatus>,
    tail_discontinuities: u32,
    /// Premier statut signalé au démarrage.
    first_status: CaptureStatus,
    /// Vrai quand tous les blocs ont été poussés.
    pub done: Arc<AtomicBool>,
    /// Durée d'un `stop()` lent (capture qui tarde à s'arrêter).
    stop_delay: Option<Duration>,
}

impl FakeBackend {
    pub fn new(format: CaptureFormat, samples: Vec<f32>) -> Self {
        FakeBackend {
            format,
            samples: Arc::new(samples),
            media_at: Vec::new(),
            pace: Some(Duration::from_micros(200)),
            stop: Arc::new(AtomicBool::new(false)),
            thread: None,
            tail_statuses: Vec::new(),
            tail_discontinuities: 0,
            first_status: CaptureStatus::Running,
            done: Arc::new(AtomicBool::new(false)),
            stop_delay: None,
        }
    }
    /// Après le dernier bloc : `discontinuities` trous signalés puis `status`.
    pub fn then(mut self, discontinuities: u32, status: CaptureStatus) -> Self {
        self.tail_discontinuities += discontinuities;
        self.tail_statuses.push(status);
        self
    }
    pub fn media_at(mut self, t_s: f32, event: MediaEvent, media: &FakeMedia) -> Self {
        self.media_at.push((t_s, event, media.clone()));
        self
    }
    pub fn unpaced(mut self) -> Self {
        self.pace = None;
        self
    }
    /// Premier statut signalé au démarrage (par défaut `Running`). Utilisé par psb-control.
    #[allow(dead_code)]
    pub fn starting_with(mut self, status: CaptureStatus) -> Self {
        self.first_status = status;
        self
    }
    /// `stop()` met `d` à rendre la main. Utilisé par psb-control (arrêt lent).
    #[allow(dead_code)]
    pub fn slow_stop(mut self, d: Duration) -> Self {
        self.stop_delay = Some(d);
        self
    }
    /// Drapeau levé par `stop()`. Utilisé par psb-control.
    #[allow(dead_code)]
    pub fn stopped(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }
}

impl AudioBackend for FakeBackend {
    fn list_sources(&self) -> Result<Vec<SourceInfo>, AudioError> {
        Ok(Vec::new())
    }
    fn supports_app_capture(&self) -> bool {
        true
    }
    fn start(
        &mut self,
        _source: &SourceId,
        mut sink: Box<dyn AudioSink>,
    ) -> Result<CaptureFormat, AudioError> {
        let (format, samples, stop, done, pace) = (
            self.format,
            self.samples.clone(),
            self.stop.clone(),
            self.done.clone(),
            self.pace,
        );
        let mut schedule = std::mem::take(&mut self.media_at);
        schedule.sort_by(|a, b| a.0.total_cmp(&b.0));
        let tail_statuses = std::mem::take(&mut self.tail_statuses);
        let tail_discontinuities = self.tail_discontinuities;
        let first_status = self.first_status.clone();
        self.thread = Some(std::thread::spawn(move || {
            sink.on_status(first_status);
            let ch = format.channels as usize;
            let mut next = 0;
            for (i, block) in samples.chunks(480 * ch).enumerate() {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let t = (i * 480) as f32 / format.sample_rate as f32;
                while next < schedule.len() && schedule[next].0 <= t {
                    if let Some(s) = schedule[next].2.sink.lock().unwrap().as_mut() {
                        s(schedule[next].1.clone());
                    }
                    next += 1;
                }
                let started = Instant::now();
                sink.on_samples(block);
                if let Some(p) = pace {
                    while started.elapsed() < p {
                        std::thread::yield_now();
                    }
                }
            }
            for _ in 0..tail_discontinuities {
                sink.on_discontinuity();
            }
            for s in tail_statuses {
                sink.on_status(s);
            }
            done.store(true, Ordering::Relaxed);
        }));
        Ok(self.format)
    }
    fn stop(&mut self) {
        if let Some(d) = self.stop_delay {
            std::thread::sleep(d);
        }
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Tampon d'écriture partagé (trace en mémoire).
#[derive(Clone, Default)]
pub struct SharedBuf(pub Arc<Mutex<Vec<u8>>>);

impl std::io::Write for SharedBuf {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
