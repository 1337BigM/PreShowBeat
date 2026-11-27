//! Capture WASAPI dans un thread dédié : application (loopback de processus, avec
//! ré-attache) ou sortie système (loopback de périphérique).

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use wasapi::{
    AudioCaptureClient, AudioClient, DeviceEnumerator, Direction, Handle, SampleType, StreamMode,
    WaveFormat,
};

use super::{ProcessTable, boost_thread, init_com, sessions, windows_build};
use crate::logic::{
    ReattachWatcher, WatchEvent, find_targets, silence_frames, supports_app_capture,
};
use crate::types::{
    AudioBackend, AudioError, AudioSink, CaptureFormat, CaptureStatus, SourceId, SourceInfo,
};

const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
/// Attente maximale d'un paquet avant d'injecter du silence.
const WAIT_MS: u32 = 50;
/// Intervalle de sondage de la table des processus (ré-attache et nouvel essai).
const WATCH_EVERY: Duration = Duration::from_secs(1);

fn os(e: impl std::fmt::Display) -> AudioError {
    AudioError::Os(e.to_string())
}

/// Client de capture initialisé (objets COM : vivent dans le thread de capture).
struct Stream {
    client: AudioClient,
    capture: AudioCaptureClient,
    event: Handle,
    /// Aucun paquet lu : le drapeau de discontinuité du premier paquet est normal.
    fresh: bool,
}

impl Stream {
    fn open(mut client: AudioClient) -> Result<Stream, AudioError> {
        let format = WaveFormat::new(
            32,
            32,
            SampleType::Float,
            SAMPLE_RATE as usize,
            CHANNELS as usize,
            None,
        );
        let mode = StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: 0,
        };
        client
            .initialize_client(&format, Direction::Capture, mode, None)
            .map_err(os)?;
        let event = client.set_get_eventhandle().map_err(os)?;
        let capture = client.get_audiocaptureclient().map_err(os)?;
        client.start_stream().map_err(os)?;
        Ok(Stream {
            client,
            capture,
            event,
            fresh: true,
        })
    }

    fn for_app(pid: u32) -> Result<Stream, AudioError> {
        Stream::open(AudioClient::new_application_loopback_client(pid, true).map_err(os)?)
    }

    fn for_output(device_id: Option<&str>) -> Result<Stream, AudioError> {
        let enumerator = DeviceEnumerator::new().map_err(os)?;
        let device = match device_id {
            None => enumerator.get_default_device(Direction::Render),
            Some(id) => enumerator.get_device(id),
        }
        .map_err(|e| AudioError::SourceNotFound(format!("sortie {device_id:?} : {e}")))?;
        Stream::open(device.get_iaudioclient().map_err(os)?)
    }

    /// Lit les paquets disponibles ; `true` si des données ont été livrées.
    /// Les paquets « silent » sont déjà remis à zéro par `wasapi`.
    fn pump(
        &mut self,
        bytes: &mut VecDeque<u8>,
        sink: &mut dyn AudioSink,
        out: &mut Vec<f32>,
    ) -> Result<bool, AudioError> {
        let mut got = false;
        while self
            .capture
            .get_next_packet_size()
            .map_err(os)?
            .unwrap_or(0)
            > 0
        {
            let info = self.capture.read_from_device_to_deque(bytes).map_err(os)?;
            if info.flags.data_discontinuity && !self.fresh {
                sink.on_discontinuity();
            }
            self.fresh = false;
            got = true;
        }
        if got {
            out.clear();
            let n = bytes.len() / 4 * 4;
            let mut it = bytes.drain(..n);
            while let (Some(a), Some(b), Some(c), Some(d)) =
                (it.next(), it.next(), it.next(), it.next())
            {
                out.push(f32::from_le_bytes([a, b, c, d]));
            }
            sink.on_samples(out);
        }
        Ok(got)
    }

    fn stop(&self) {
        let _ = self.client.stop_stream();
    }
}

/// Injecte le silence correspondant au temps écoulé sans données.
fn fill_silence(since: &mut Instant, sink: &mut dyn AudioSink, zeros: &mut Vec<f32>) {
    let waited = since.elapsed().as_millis().min(1000) as u32;
    let frames = silence_frames(waited, SAMPLE_RATE);
    if frames > 0 {
        zeros.clear();
        zeros.resize(frames * CHANNELS as usize, 0.0);
        sink.on_samples(zeros);
        *since = Instant::now();
    }
}

/// Sondage de la table des processus (coûteux) dans son propre thread, hors du thread
/// temps réel : envoie `find_targets` à chaque tour, s'arrête quand l'un des canaux se ferme.
struct ProcessWatch {
    targets: mpsc::Receiver<Vec<u32>>,
    stop: mpsc::Sender<()>,
    thread: JoinHandle<()>,
}

impl ProcessWatch {
    fn spawn(exe: String) -> Result<ProcessWatch, AudioError> {
        let (targets_tx, targets) = mpsc::channel();
        let (stop, stop_rx) = mpsc::channel::<()>();
        let thread = std::thread::Builder::new()
            .name("psb-watch".into())
            .spawn(move || {
                let mut procs = ProcessTable::new();
                loop {
                    if targets_tx
                        .send(find_targets(&procs.snapshot(), &exe))
                        .is_err()
                    {
                        break;
                    }
                    if !matches!(
                        stop_rx.recv_timeout(WATCH_EVERY),
                        Err(mpsc::RecvTimeoutError::Timeout)
                    ) {
                        break;
                    }
                }
            })
            .map_err(os)?;
        Ok(ProcessWatch {
            targets,
            stop,
            thread,
        })
    }

    /// Dernier résultat de sondage reçu depuis l'appel précédent.
    fn latest(&self) -> Option<Vec<u32>> {
        self.targets.try_iter().last()
    }

    fn join(self) {
        drop(self.stop);
        drop(self.targets);
        let _ = self.thread.join();
    }
}

/// Signale `SourceLost` une seule fois jusqu'à la prochaine capture réussie.
fn report_lost(sink: &mut dyn AudioSink, lost_reported: &mut bool) {
    if !*lost_reported {
        *lost_reported = true;
        sink.on_status(CaptureStatus::SourceLost);
    }
}

fn run_app(exe: String, watch: ProcessWatch, stop: Arc<AtomicBool>, mut sink: Box<dyn AudioSink>) {
    init_com();
    boost_thread();
    let mut watcher = ReattachWatcher::new(exe.clone());
    let mut stream: Option<Stream> = None;
    let mut ever_found = false;
    // `SourceLost` déjà signalé depuis la dernière capture réussie.
    let mut lost_reported = false;
    let mut open_failures = 0u32;
    let (mut bytes, mut buf, mut zeros) = (VecDeque::new(), Vec::new(), Vec::new());
    let mut last_data = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        if let Some(candidates) = watch.latest() {
            match watcher.observe(&candidates) {
                WatchEvent::Unchanged => {}
                WatchEvent::Lost => {
                    if let Some(s) = stream.take() {
                        s.stop();
                    }
                    if !lost_reported {
                        tracing::warn!("source perdue : {exe}");
                    }
                    report_lost(sink.as_mut(), &mut lost_reported);
                }
                WatchEvent::Found(pid) => {
                    if let Some(s) = stream.take() {
                        s.stop();
                    }
                    match Stream::for_app(pid) {
                        Ok(s) => {
                            stream = Some(s);
                            sink.on_status(if ever_found {
                                CaptureStatus::Reattached
                            } else {
                                CaptureStatus::Running
                            });
                            ever_found = true;
                            lost_reported = false;
                            open_failures = 0;
                        }
                        Err(e) => {
                            if open_failures == 0 {
                                tracing::warn!("capture de {exe} impossible, nouvel essai : {e}");
                            } else {
                                tracing::debug!(
                                    "capture de {exe} impossible ({open_failures}) : {e}"
                                );
                            }
                            open_failures = open_failures.saturating_add(1);
                            report_lost(sink.as_mut(), &mut lost_reported);
                            // Un nouvel observateur redonnera `Found` au prochain sondage.
                            watcher = ReattachWatcher::new(exe.clone());
                        }
                    }
                }
            }
        }
        match stream.as_mut() {
            Some(s) => {
                match s.pump(&mut bytes, sink.as_mut(), &mut buf) {
                    Ok(true) => last_data = Instant::now(),
                    Ok(false) => {}
                    Err(e) => {
                        tracing::warn!("flux interrompu : {e}");
                        stream = None;
                        watcher = ReattachWatcher::new(exe.clone());
                    }
                }
                if let Some(s) = &stream
                    && s.event.wait_for_event(WAIT_MS).is_err()
                {
                    fill_silence(&mut last_data, sink.as_mut(), &mut zeros);
                }
            }
            None => {
                std::thread::sleep(Duration::from_millis(WAIT_MS as u64));
                fill_silence(&mut last_data, sink.as_mut(), &mut zeros);
            }
        }
    }
    if let Some(s) = stream {
        s.stop();
    }
    watch.join();
}

fn run_output(mut stream: Stream, stop: Arc<AtomicBool>, mut sink: Box<dyn AudioSink>) {
    boost_thread();
    sink.on_status(CaptureStatus::Running);
    let (mut bytes, mut buf, mut zeros) = (VecDeque::new(), Vec::new(), Vec::new());
    let mut last_data = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        match stream.pump(&mut bytes, sink.as_mut(), &mut buf) {
            Ok(true) => last_data = Instant::now(),
            Ok(false) => {}
            Err(e) => {
                tracing::warn!("sortie perdue : {e}");
                sink.on_status(CaptureStatus::SourceLost);
                break;
            }
        }
        if stream.event.wait_for_event(WAIT_MS).is_err() {
            // Une sortie muette ne livre aucun paquet : silence synthétique (note J0).
            fill_silence(&mut last_data, sink.as_mut(), &mut zeros);
        }
    }
    stream.stop();
}

/// Capture audio WASAPI.
pub struct WasapiBackend {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl WasapiBackend {
    pub fn new() -> Result<Self, AudioError> {
        Ok(WasapiBackend {
            stop: Arc::new(AtomicBool::new(false)),
            thread: None,
        })
    }
}

impl AudioBackend for WasapiBackend {
    fn list_sources(&self) -> Result<Vec<SourceInfo>, AudioError> {
        init_com();
        sessions::list_sources(self.supports_app_capture())
    }

    fn supports_app_capture(&self) -> bool {
        supports_app_capture(windows_build())
    }

    fn start(
        &mut self,
        source: &SourceId,
        sink: Box<dyn AudioSink>,
    ) -> Result<CaptureFormat, AudioError> {
        self.stop();
        self.stop = Arc::new(AtomicBool::new(false));
        let stop = self.stop.clone();
        let format = CaptureFormat {
            sample_rate: SAMPLE_RATE,
            channels: CHANNELS,
        };
        match source.clone() {
            SourceId::App { exe } => {
                if !self.supports_app_capture() {
                    return Err(AudioError::AppCaptureUnsupported);
                }
                let watch = ProcessWatch::spawn(exe.clone())?;
                self.thread = Some(
                    std::thread::Builder::new()
                        .name("psb-capture".into())
                        .spawn(move || run_app(exe, watch, stop, sink))
                        .map_err(os)?,
                );
            }
            SourceId::System { device_id } => {
                // Les objets COM ne traversent pas les threads : on ouvre dans le thread
                // et on remonte le résultat de l'ouverture pour une erreur synchrone.
                let (tx, rx) = mpsc::channel::<Result<(), AudioError>>();
                self.thread = Some(
                    std::thread::Builder::new()
                        .name("psb-capture".into())
                        .spawn(move || {
                            init_com();
                            match Stream::for_output(device_id.as_deref()) {
                                Ok(stream) => {
                                    let _ = tx.send(Ok(()));
                                    run_output(stream, stop, sink);
                                }
                                Err(e) => {
                                    let _ = tx.send(Err(e));
                                }
                            }
                        })
                        .map_err(os)?,
                );
                rx.recv().map_err(os)??;
            }
        }
        Ok(format)
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for WasapiBackend {
    fn drop(&mut self) {
        self.stop();
    }
}
