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

    /// Flux de la sortie demandée (`None` = sortie par défaut) et identifiant du
    /// périphérique réellement ouvert.
    fn for_output(device_id: Option<&str>) -> Result<(Stream, String), AudioError> {
        let enumerator = DeviceEnumerator::new().map_err(os)?;
        let device = match device_id {
            None => enumerator.get_default_device(Direction::Render),
            Some(id) => enumerator.get_device(id),
        }
        .map_err(|e| AudioError::SourceNotFound(format!("sortie {device_id:?} : {e}")))?;
        let id = device.get_id().map_err(os)?;
        Ok((Stream::open(device.get_iaudioclient().map_err(os)?)?, id))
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

/// Sondage périodique (table des processus, sortie par défaut) dans son propre thread,
/// hors du thread temps réel : envoie le résultat de `probe` à chaque tour et s'arrête
/// quand l'un des canaux se ferme.
struct Poller<T> {
    results: mpsc::Receiver<T>,
    stop: mpsc::Sender<()>,
    thread: JoinHandle<()>,
}

impl<T: Send + 'static> Poller<T> {
    fn spawn(
        name: &str,
        mut probe: impl FnMut() -> T + Send + 'static,
    ) -> Result<Poller<T>, AudioError> {
        let (results_tx, results) = mpsc::channel();
        let (stop, stop_rx) = mpsc::channel::<()>();
        let thread = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                loop {
                    if results_tx.send(probe()).is_err() {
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
        Ok(Poller {
            results,
            stop,
            thread,
        })
    }

    /// Dernier résultat reçu depuis l'appel précédent.
    fn latest(&self) -> Option<T> {
        self.results.try_iter().last()
    }

    fn join(self) {
        drop(self.stop);
        drop(self.results);
        let _ = self.thread.join();
    }
}

/// PID racines candidats de l'application cible.
fn process_watch(exe: String) -> Result<Poller<Vec<u32>>, AudioError> {
    let mut procs: Option<ProcessTable> = None;
    Poller::spawn("psb-watch", move || {
        let procs = procs.get_or_insert_with(ProcessTable::new);
        find_targets(&procs.snapshot(), &exe)
    })
}

/// Identifiant de la sortie par défaut (`None` si illisible).
fn default_output_watch() -> Result<Poller<Option<String>>, AudioError> {
    Poller::spawn("psb-default-out", || {
        init_com();
        DeviceEnumerator::new()
            .and_then(|e| e.get_default_device(Direction::Render))
            .and_then(|d| d.get_id())
            .ok()
    })
}

/// Signale `SourceLost` une seule fois jusqu'à la prochaine capture réussie.
fn report_lost(sink: &mut dyn AudioSink, lost_reported: &mut bool) {
    if !*lost_reported {
        *lost_reported = true;
        sink.on_status(CaptureStatus::SourceLost);
    }
}

fn run_app(
    exe: String,
    watch: Poller<Vec<u32>>,
    stop: Arc<AtomicBool>,
    mut sink: Box<dyn AudioSink>,
) {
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

/// Capture d'une sortie de rendu : nouvel essai chaque seconde si elle disparaît ;
/// pour la sortie par défaut (`default_watch`), réouverture quand elle change.
fn run_output(
    device_id: Option<String>,
    first: (Stream, String),
    default_watch: Option<Poller<Option<String>>>,
    stop: Arc<AtomicBool>,
    mut sink: Box<dyn AudioSink>,
) {
    boost_thread();
    sink.on_status(CaptureStatus::Running);
    let (mut stream, mut opened) = (Some(first.0), first.1);
    let mut lost_reported = false;
    let mut open_failures = 0u32;
    let mut retry_at = Instant::now();
    let (mut bytes, mut buf, mut zeros) = (VecDeque::new(), Vec::new(), Vec::new());
    let mut last_data = Instant::now();
    let label = device_id.as_deref().unwrap_or("par défaut").to_string();
    while !stop.load(Ordering::Relaxed) {
        if let Some(Some(id)) = default_watch.as_ref().and_then(Poller::latest)
            && id != opened
            && let Some(s) = stream.take()
        {
            tracing::info!("sortie par défaut changée : réouverture");
            s.stop();
            retry_at = Instant::now();
        }
        if stream.is_none() && Instant::now() >= retry_at {
            retry_at = Instant::now() + WATCH_EVERY;
            match Stream::for_output(device_id.as_deref()) {
                Ok((s, id)) => {
                    stream = Some(s);
                    opened = id;
                    sink.on_status(CaptureStatus::Reattached);
                    lost_reported = false;
                    open_failures = 0;
                }
                Err(e) => {
                    if open_failures == 0 {
                        tracing::warn!("sortie {label} indisponible, nouvel essai : {e}");
                    } else {
                        tracing::debug!("sortie {label} indisponible ({open_failures}) : {e}");
                    }
                    open_failures = open_failures.saturating_add(1);
                    report_lost(sink.as_mut(), &mut lost_reported);
                }
            }
        }
        match stream.as_mut() {
            Some(s) => {
                match s.pump(&mut bytes, sink.as_mut(), &mut buf) {
                    Ok(true) => last_data = Instant::now(),
                    Ok(false) => {}
                    Err(e) => {
                        tracing::warn!("sortie {label} perdue : {e}");
                        report_lost(sink.as_mut(), &mut lost_reported);
                        stream = None;
                        retry_at = Instant::now() + WATCH_EVERY;
                    }
                }
                // Une sortie muette ne livre aucun paquet : silence synthétique (note J0).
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
    if let Some(w) = default_watch {
        w.join();
    }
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
                let watch = process_watch(exe.clone())?;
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
                let default_watch = match device_id {
                    None => Some(default_output_watch()?),
                    Some(_) => None,
                };
                self.thread = Some(
                    std::thread::Builder::new()
                        .name("psb-capture".into())
                        .spawn(move || {
                            init_com();
                            match Stream::for_output(device_id.as_deref()) {
                                Ok(first) => {
                                    let _ = tx.send(Ok(()));
                                    run_output(device_id, first, default_watch, stop, sink);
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
