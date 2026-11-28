#[allow(dead_code)]
#[path = "../../psb-engine/tests/support/fake.rs"]
mod fake;
#[path = "../../psb-core/tests/support/mod.rs"]
mod support;

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use fake::FakeBackend;
use futures_util::{SinkExt, StreamExt};
use psb_audio::{
    AudioBackend, AudioError, CaptureFormat, CaptureStatus, MediaEvents, SourceId, SourceInfo,
};
use psb_control::{
    ControlError, Controller, ControllerWorker, LoadOutcome, LogoStore, MAX_LOGO_BYTES,
    MemoryLogoStore, MemoryStore, Notice, Persisted, Platform, Saver, startup_source,
    visible_sources,
};
use psb_core::{AnalysisPatch, Settings, SettingsPatch};
use psb_engine::EngineWarning;
use psb_server::protocol::CaptureState;
use psb_server::{Asset, MemoryAssets, ServerConfig, ServerHandle};
use support::{Gen, SR};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>;
type Make = Box<dyn Fn() -> Result<FakeBackend, AudioError> + Send + Sync>;

const STEREO_48K: CaptureFormat = CaptureFormat {
    sample_rate: 48_000,
    channels: 2,
};

fn app(exe: &str, active: bool) -> SourceInfo {
    SourceInfo {
        id: SourceId::App { exe: exe.into() },
        label: exe.trim_end_matches(".exe").into(),
        active,
    }
}

fn system() -> SourceInfo {
    SourceInfo {
        id: SourceId::System { device_id: None },
        label: "Sortie par défaut".into(),
        active: true,
    }
}

/// Fausse capture d'un couplet EDM de `secs` secondes. La synthèse (≈ 20 ms par seconde
/// d'audio) n'est faite qu'une fois par durée : la refaire à chaque création de capture
/// rendait les tests de changement de source plus lents que leur délai de garde en CI.
fn verse(secs: f32) -> FakeBackend {
    static CACHE: OnceLock<Mutex<HashMap<u32, Arc<Vec<f32>>>>> = OnceLock::new();
    let stereo = CACHE
        .get_or_init(Mutex::default)
        .lock()
        .unwrap()
        .entry(secs.to_bits())
        .or_insert_with(|| {
            let mono = Gen::new(SR).edm_verse(secs);
            Arc::new(mono.iter().flat_map(|&s| [s, s]).collect())
        })
        .clone();
    FakeBackend::new(STEREO_48K, stereo.to_vec())
}

struct FakePlatform {
    sources: Vec<SourceInfo>,
    /// Nombre d'énumérations des sources demandées à la plateforme.
    lists: Arc<AtomicUsize>,
    app_capture: bool,
    make: Make,
    stops: Arc<Mutex<Vec<Arc<AtomicBool>>>>,
}

impl Platform for FakePlatform {
    fn list_sources(&self) -> Result<Vec<SourceInfo>, AudioError> {
        self.lists.fetch_add(1, Ordering::SeqCst);
        Ok(self.sources.clone())
    }
    fn supports_app_capture(&self) -> bool {
        self.app_capture
    }
    fn backend(&self) -> Result<Box<dyn AudioBackend>, AudioError> {
        let b = (self.make)()?;
        self.stops.lock().unwrap().push(b.stopped());
        Ok(Box::new(b))
    }
    fn media(&self) -> Option<Box<dyn MediaEvents>> {
        None
    }
}

struct Rig {
    rt: tokio::runtime::Runtime,
    server: Arc<ServerHandle>,
    store: MemoryStore,
    logo: MemoryLogoStore,
    notices: Arc<Mutex<Vec<Notice>>>,
    stops: Arc<Mutex<Vec<Arc<AtomicBool>>>>,
    /// Levé juste avant la panne simulée du thread d'analyse.
    crashed: Arc<AtomicBool>,
    lists: Arc<AtomicUsize>,
}

impl Rig {
    fn ws(&self) -> Ws {
        let port = self.server.port();
        self.rt.block_on(async {
            let (mut c, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/ws"))
                .await
                .unwrap();
            c.send(Message::text(r#"{"type":"hello","role":"preview"}"#))
                .await
                .unwrap();
            c
        })
    }

    /// Premier message du type demandé qui satisfait `pred`, en moins de `within`.
    fn wait_msg(
        &self,
        c: &mut Ws,
        kind: &str,
        within: Duration,
        pred: impl Fn(&serde_json::Value) -> bool,
    ) -> Option<serde_json::Value> {
        self.rt.block_on(async {
            tokio::time::timeout(within, async {
                loop {
                    let Some(Ok(Message::Text(t))) = c.next().await else {
                        continue;
                    };
                    let v: serde_json::Value = serde_json::from_str(&t).unwrap();
                    if v["type"] == kind && pred(&v) {
                        return v;
                    }
                }
            })
            .await
            .ok()
        })
    }

    fn capture(&self) -> CaptureState {
        self.server.status().capture
    }
}

fn rig_with(
    sources: Vec<SourceInfo>,
    app_capture: bool,
    make: Make,
    persisted: Persisted,
    outcome: LoadOutcome,
    save_delay: Duration,
) -> (Rig, Controller) {
    rig_with_logo(
        sources,
        app_capture,
        make,
        persisted,
        outcome,
        save_delay,
        MemoryLogoStore::default(),
    )
}

fn rig_with_logo(
    sources: Vec<SourceInfo>,
    app_capture: bool,
    make: Make,
    persisted: Persisted,
    outcome: LoadOutcome,
    save_delay: Duration,
    logo: MemoryLogoStore,
) -> (Rig, Controller) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut assets = HashMap::new();
    assets.insert(
        "index.html".to_string(),
        Asset {
            bytes: Cow::Borrowed(b"<html></html>"),
            mime: "text/html",
        },
    );
    let server = Arc::new(
        rt.block_on(psb_server::start(
            ServerConfig {
                ports: 0..=0,
                assets: Arc::new(MemoryAssets(assets)),
                allowed_origins: Vec::new(),
                logo: Some(Arc::new(logo.clone())),
            },
            Settings::default(),
        ))
        .unwrap(),
    );
    let store = MemoryStore::default();
    let notices = Arc::new(Mutex::new(Vec::new()));
    let stops = Arc::new(Mutex::new(Vec::new()));
    let lists = Arc::new(AtomicUsize::new(0));
    let platform = Arc::new(FakePlatform {
        sources,
        lists: lists.clone(),
        app_capture,
        make,
        stops: stops.clone(),
    });
    let sink = notices.clone();
    let crashed = Arc::new(AtomicBool::new(false));
    let crash = crashed.clone();
    let controller = Controller::new(
        platform,
        server.clone(),
        Arc::new(logo.clone()),
        persisted,
        outcome,
        Saver::spawn(Box::new(store.clone()), save_delay),
        // Une discontinuité fait paniquer le thread d'analyse (seul moyen de simuler un
        // moteur mort) ; aucun autre test n'en produit.
        Arc::new(move |n| {
            if matches!(n, Notice::Engine(EngineWarning::Discontinuities { .. })) {
                crash.store(true, Ordering::SeqCst);
                panic!("thread d'analyse interrompu (simulation)");
            }
            sink.lock().unwrap().push(n)
        }),
    );
    let rig = Rig {
        rt,
        server,
        store,
        logo,
        notices,
        stops,
        crashed,
        lists,
    };
    (rig, controller)
}

fn rig(make: Make) -> (Rig, Controller) {
    rig_with(
        vec![system(), app("A.exe", true), app("B.exe", false)],
        true,
        make,
        Persisted::default(),
        LoadOutcome::Fresh,
        Duration::from_millis(50),
    )
}

fn a() -> SourceId {
    SourceId::App {
        exe: "A.exe".into(),
    }
}

fn b() -> SourceId {
    SourceId::App {
        exe: "B.exe".into(),
    }
}

fn wait_until(within: Duration, cond: impl Fn() -> bool) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < within {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    cond()
}

#[test]
fn startup_source_rules() {
    let sources = [system(), app("Metrolist.exe", false)];
    let metrolist = SourceId::App {
        exe: "Metrolist.exe".into(),
    };
    assert_eq!(
        startup_source(Some(&metrolist), &sources, true),
        Some(metrolist.clone()),
        "listée mais muette"
    );
    assert_eq!(startup_source(Some(&metrolist), &[system()], true), None);
    assert_eq!(startup_source(Some(&metrolist), &sources, false), None);
    let sys = SourceId::System { device_id: None };
    assert_eq!(startup_source(Some(&sys), &[], false), Some(sys));
    let device = SourceId::System {
        device_id: Some("x".into()),
    };
    assert_eq!(startup_source(Some(&device), &sources, true), None);
    assert_eq!(startup_source(None, &sources, true), None);
    let shouty = SourceId::App {
        exe: "metrolist.EXE".into(),
    };
    assert_eq!(
        startup_source(Some(&shouty), &sources, true),
        Some(metrolist)
    );
}

#[test]
fn windows10_lists_only_system_outputs() {
    let all = vec![system(), app("A.exe", true)];
    let views = visible_sources(all.clone(), false);
    assert_eq!(views.len(), 1);
    assert_eq!(views[0].id, "system");
    assert_eq!(visible_sources(all, true)[1].id, "A.exe");
}

#[test]
fn select_then_stop_reports_states() {
    let (rig, mut c) = rig(Box::new(|| Ok(verse(20.0))));
    let mut ws = rig.ws();
    let any = Duration::from_secs(2);
    c.select_source(a()).unwrap();
    let st = rig.wait_msg(&mut ws, "status", any, |_| true).unwrap();
    assert_eq!(
        (st["capture"].as_str(), st["source"].as_str()),
        (Some("starting"), Some("A"))
    );
    assert!(
        rig.wait_msg(&mut ws, "status", any, |v| v["capture"] == "running")
            .is_some()
    );
    assert_eq!(c.snapshot().source.as_deref(), Some("A.exe"));
    c.stop_capture().unwrap();
    assert_eq!(rig.capture(), CaptureState::Stopped);
    assert!(rig.stops.lock().unwrap()[0].load(Ordering::Relaxed));
}

#[test]
fn initial_source_lost_is_not_overwritten() {
    let (rig, mut c) = rig(Box::new(|| {
        Ok(verse(20.0).starting_with(CaptureStatus::SourceLost))
    }));
    c.select_source(a()).unwrap();
    assert!(wait_until(Duration::from_secs(5), || rig.capture()
        == CaptureState::Lost));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(rig.capture(), CaptureState::Lost);
}

// Review Focus 1
#[test]
fn switching_source_keeps_overlay_fed() {
    let (rig, mut c) = rig(Box::new(|| Ok(verse(60.0))));
    c.select_source(a()).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let mut ws = rig.ws();
    let late = |v: &serde_json::Value| v["t"].as_u64().unwrap() > 5_000;
    assert!(
        rig.wait_msg(&mut ws, "frame", Duration::from_secs(2), late)
            .is_some(),
        "la source A doit déjà émettre"
    );
    c.select_source(b()).unwrap();
    let early = |v: &serde_json::Value| v["t"].as_u64().unwrap() < 1_000;
    assert!(
        rig.wait_msg(&mut ws, "frame", Duration::from_secs(1), early)
            .is_some(),
        "aucune trame de la source B"
    );
    // Le statut et les trames suivent deux canaux : leur ordre d'arrivée n'est pas garanti.
    assert!(wait_until(Duration::from_secs(5), || {
        let st = rig.server.status();
        st.capture == CaptureState::Running && st.source.as_deref() == Some("B")
    }));
}

// Review Focus 2
#[test]
fn rapid_switches_never_deadlock() {
    let (rig, c) = rig(Box::new(|| Ok(verse(20.0))));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut c = c;
        for i in 0..10 {
            c.select_source(if i % 2 == 0 { a() } else { b() }).unwrap();
        }
        tx.send(c).unwrap();
    });
    let c = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("interblocage pendant les changements de source");
    assert!(wait_until(Duration::from_secs(1), || {
        rig.server.status().capture == CaptureState::Running
    }));
    std::thread::sleep(Duration::from_millis(200));
    let st = rig.server.status();
    assert_eq!(
        (st.capture, st.source.as_deref()),
        (CaptureState::Running, Some("B"))
    );
    let stops = rig.stops.lock().unwrap();
    assert_eq!(stops.len(), 10);
    assert!(
        stops[..9].iter().all(|s| s.load(Ordering::Relaxed)),
        "chaque moteur précédent est arrêté"
    );
    drop(stops);
    c.shutdown().unwrap();
}

#[test]
fn settings_update_reaches_engine_server_and_store() {
    let (rig, mut c) = rig(Box::new(|| Ok(verse(20.0))));
    let mut ws = rig.ws();
    let patch = SettingsPatch {
        analysis: Some(AnalysisPatch {
            drop_threshold: Some(0.6),
            ..Default::default()
        }),
        visual: None,
    };
    let out = c.update_settings(&patch);
    assert_eq!(out.analysis.drop_threshold, 0.6);
    let msg = rig
        .wait_msg(&mut ws, "settings", Duration::from_secs(1), |_| true)
        .unwrap();
    assert_eq!(msg["settings"]["analysis"]["drop_threshold"], 0.6);
    assert!(wait_until(Duration::from_secs(1), || rig.store.writes() == 1));
    assert_eq!(
        rig.store.last().unwrap().settings.analysis.drop_threshold,
        0.6
    );
    assert_eq!(c.snapshot().settings, out);
}

#[test]
fn start_failure_is_reported_and_state_is_stopped() {
    let (rig, mut c) = rig(Box::new(|| {
        Err(AudioError::Os("périphérique absent".into()))
    }));
    assert!(c.select_source(a()).is_err());
    assert_eq!(rig.capture(), CaptureState::Stopped);
    assert!(
        rig.notices
            .lock()
            .unwrap()
            .iter()
            .any(|n| matches!(n, Notice::CaptureFailed(_)))
    );
}

#[test]
fn recovered_settings_emit_a_notice() {
    let (rig, _c) = rig_with(
        vec![system()],
        true,
        Box::new(|| Ok(verse(1.0))),
        Persisted::default(),
        LoadOutcome::Recovered,
        Duration::from_millis(50),
    );
    assert_eq!(*rig.notices.lock().unwrap(), [Notice::SettingsRecovered]);
}

#[test]
fn auto_start_uses_the_last_listed_source() {
    let persisted = Persisted {
        last_source: Some(b()),
        ..Persisted::default()
    };
    let (rig, mut c) = rig_with(
        vec![system(), app("A.exe", true), app("B.exe", false)],
        true,
        Box::new(|| Ok(verse(20.0))),
        persisted,
        LoadOutcome::Loaded,
        Duration::from_millis(50),
    );
    assert_eq!(c.auto_start().unwrap(), Some(b()));
    assert!(wait_until(Duration::from_secs(1), || rig.capture()
        == CaptureState::Running));
}

// Review Focus 5
#[test]
fn shutdown_stops_capture_and_flushes_settings() {
    let (rig, mut c) = rig_with(
        vec![system(), app("A.exe", true)],
        true,
        Box::new(|| Ok(verse(20.0).starting_with(CaptureStatus::SourceLost))),
        Persisted::default(),
        LoadOutcome::Fresh,
        Duration::from_secs(10),
    );
    c.select_source(a()).unwrap();
    let patch = SettingsPatch {
        analysis: Some(AnalysisPatch {
            smoothing: Some(0.9),
            ..Default::default()
        }),
        visual: None,
    };
    let expected = c.update_settings(&patch);
    let t0 = Instant::now();
    c.shutdown().unwrap();
    assert!(t0.elapsed() < Duration::from_secs(1));
    assert!(rig.stops.lock().unwrap()[0].load(Ordering::Relaxed));
    let last = rig.store.last().unwrap();
    assert_eq!(last.settings, expected);
    assert_eq!(last.last_source, Some(a()));
}

fn intensity(v: f32) -> SettingsPatch {
    SettingsPatch {
        analysis: None,
        visual: Some(psb_core::VisualPatch {
            effect_intensity: Some(v),
            ..Default::default()
        }),
    }
}

// Revue finale : commandes de l'UI concurrentes (clics et curseurs pendant un changement).
#[test]
fn queued_commands_keep_order_and_only_the_last_select_counts() {
    let (rig, c) = rig(Box::new(|| Ok(verse(20.0))));
    let worker = ControllerWorker::spawn(c);
    let selects: Vec<_> = [a(), b(), a(), b()]
        .into_iter()
        .map(|id| worker.select_source(id))
        .collect();
    let patches: Vec<_> = (1..=10)
        .map(|i| worker.call(move |c| c.update_settings(&intensity(i as f32 / 10.0))))
        .collect();
    for rx in selects {
        rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    }
    let last = patches
        .into_iter()
        .map(|rx| rx.recv_timeout(Duration::from_secs(5)).unwrap())
        .last()
        .unwrap();
    assert_eq!(last.visual.effect_intensity, 1.0);
    let snap = worker.call(|c| c.snapshot()).recv().unwrap();
    assert_eq!(
        snap.settings.visual.effect_intensity, 1.0,
        "ordre d'arrivée"
    );
    assert_eq!(snap.source.as_deref(), Some("B.exe"));
    assert!(
        rig.stops.lock().unwrap().len() <= 2,
        "les changements de source périmés sont sautés"
    );
    assert!(wait_until(Duration::from_secs(1), || {
        let st = rig.server.status();
        st.capture == CaptureState::Running && st.source.as_deref() == Some("B")
    }));
    let (result, server) = worker.shutdown().expect("premier arrêt");
    result.unwrap();
    assert!(Arc::ptr_eq(&server, &rig.server));
    assert!(worker.shutdown().is_none(), "second arrêt sans effet");
    assert_eq!(rig.store.last().unwrap().last_source, Some(b()));
}

// Revue finale : un moteur précédent mort ne bloque pas le changement de source.
#[test]
fn failed_stop_of_previous_engine_still_switches_source() {
    let made = Arc::new(AtomicUsize::new(0));
    let m = made.clone();
    let (rig, mut c) = rig(Box::new(move || {
        let b = verse(5.0);
        Ok(if m.fetch_add(1, Ordering::SeqCst) == 0 {
            b.then(1, CaptureStatus::Running)
        } else {
            b
        })
    }));
    c.select_source(a()).unwrap();
    assert!(
        wait_until(Duration::from_secs(5), || rig
            .crashed
            .load(Ordering::SeqCst)),
        "le moteur A aurait dû tomber"
    );
    c.select_source(b()).unwrap();
    assert!(wait_until(Duration::from_secs(1), || {
        let st = rig.server.status();
        st.capture == CaptureState::Running && st.source.as_deref() == Some("B")
    }));
    assert!(
        rig.notices
            .lock()
            .unwrap()
            .iter()
            .any(|n| matches!(n, Notice::CaptureFailed(_)))
    );
}

// Revue finale : un fichier de réglages présent mais illisible n'est jamais écrasé.
#[test]
fn unreadable_settings_are_never_overwritten() {
    let (rig, mut c) = rig_with(
        vec![system(), app("A.exe", true)],
        true,
        Box::new(|| Ok(verse(5.0))),
        Persisted::default(),
        LoadOutcome::Unreadable,
        Duration::from_millis(10),
    );
    c.select_source(a()).unwrap();
    c.update_settings(&SettingsPatch {
        analysis: Some(AnalysisPatch {
            smoothing: Some(0.9),
            ..Default::default()
        }),
        visual: None,
    });
    assert_eq!(c.snapshot().settings.analysis.smoothing, 0.9, "appliqué");
    c.shutdown().unwrap();
    assert_eq!(rig.store.writes(), 0);
    assert_eq!(*rig.notices.lock().unwrap(), [Notice::SettingsUnreadable]);
}

// --- Image centrale et compte à rebours (J4) ---

const PNG_SIG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

fn png(len: usize) -> Vec<u8> {
    let mut v = PNG_SIG.to_vec();
    v.resize(len.max(PNG_SIG.len()), 7);
    v
}

fn idle_rig() -> (Rig, Controller) {
    rig(Box::new(|| Ok(verse(20.0))))
}

#[test]
fn set_logo_bumps_rev_and_publishes() {
    let (rig, mut c) = idle_rig();
    let mut ws = rig.ws();
    let first = c.set_logo(&png(64)).unwrap();
    assert_eq!(first.visual.logo_rev, 1);
    assert!(rig.logo.exists());
    let msg = rig
        .wait_msg(&mut ws, "settings", Duration::from_secs(1), |v| {
            v["settings"]["visual"]["logo_rev"] == 1
        })
        .is_some();
    assert!(msg);
    assert_eq!(c.set_logo(&png(80)).unwrap().visual.logo_rev, 2);
    assert!(wait_until(Duration::from_secs(1), || {
        rig.store
            .last()
            .is_some_and(|p| p.settings.visual.logo_rev == 2)
    }));
    assert_eq!(psb_server::LogoSource::get(&rig.logo).unwrap().len(), 80);
}

#[test]
fn set_logo_rejects_non_png_and_oversize() {
    let (rig, mut c) = idle_rig();
    assert!(matches!(
        c.set_logo(b"GIF89a-not-a-png"),
        Err(ControlError::InvalidLogo)
    ));
    assert!(matches!(
        c.set_logo(&png(MAX_LOGO_BYTES + 1)),
        Err(ControlError::InvalidLogo)
    ));
    assert!(matches!(c.set_logo(&[]), Err(ControlError::InvalidLogo)));
    assert_eq!(c.snapshot().settings.visual.logo_rev, 0);
    assert!(!rig.logo.exists());
    assert_eq!(
        ControlError::InvalidLogo.to_string(),
        "image refusée : PNG de 2 Mo au plus attendu"
    );
}

#[test]
fn clear_logo_resets_rev() {
    let (rig, mut c) = idle_rig();
    c.set_logo(&png(64)).unwrap();
    let out = c.clear_logo().unwrap();
    assert_eq!(out.visual.logo_rev, 0);
    assert!(!rig.logo.exists());
}

#[test]
fn missing_file_resets_rev_at_startup() {
    let mut persisted = Persisted::default();
    persisted.settings = persisted.settings.with_logo_rev(4);
    let (rig, c) = rig_with_logo(
        vec![system()],
        true,
        Box::new(|| Ok(verse(20.0))),
        persisted,
        LoadOutcome::Loaded,
        Duration::from_millis(50),
        MemoryLogoStore::default(),
    );
    assert_eq!(c.snapshot().settings.visual.logo_rev, 0);
    assert!(wait_until(Duration::from_secs(1), || {
        rig.store
            .last()
            .is_some_and(|p| p.settings.visual.logo_rev == 0)
    }));
}

#[test]
fn existing_file_keeps_rev_at_startup() {
    let logo = MemoryLogoStore::default();
    logo.put(&png(64)).unwrap();
    let mut persisted = Persisted::default();
    persisted.settings = persisted.settings.with_logo_rev(4);
    let (_rig, c) = rig_with_logo(
        vec![system()],
        true,
        Box::new(|| Ok(verse(20.0))),
        persisted,
        LoadOutcome::Loaded,
        Duration::from_millis(50),
        logo,
    );
    assert_eq!(c.snapshot().settings.visual.logo_rev, 4);
}

#[test]
fn countdown_uses_settings_duration() {
    let (rig, mut c) = idle_rig();
    c.update_settings(&SettingsPatch {
        visual: Some(psb_core::VisualPatch {
            countdown_secs: Some(90),
            ..Default::default()
        }),
        analysis: None,
    });
    c.start_countdown();
    assert_eq!(rig.server.countdown().total_ms, 90_000);
    c.reset_countdown();
    assert_eq!(rig.server.countdown().total_ms, 0);
}

// --- J5 : mineurs de robustesse ---

#[test]
fn logo_rev_never_reuses_a_value() {
    let (rig, mut c) = idle_rig();
    assert_eq!(c.set_logo(&png(64)).unwrap().visual.logo_rev, 1);
    assert_eq!(c.clear_logo().unwrap().visual.logo_rev, 0);
    // Un client lent qui a manqué le retrait ne doit pas garder l'ancienne image (rév. 1).
    assert_eq!(c.set_logo(&png(64)).unwrap().visual.logo_rev, 2);
    assert!(wait_until(Duration::from_secs(1), || {
        rig.store.last().is_some_and(|p| p.logo_seq == 2)
    }));
    // Réglages relus au lancement suivant : la suite continue.
    let persisted = rig.store.last().unwrap();
    let logo = MemoryLogoStore::default();
    logo.put(&png(64)).unwrap();
    let (_rig2, mut c2) = rig_with_logo(
        vec![system()],
        true,
        Box::new(|| Ok(verse(20.0))),
        persisted,
        LoadOutcome::Loaded,
        Duration::from_millis(50),
        logo,
    );
    assert_eq!(c2.set_logo(&png(64)).unwrap().visual.logo_rev, 3);
}

#[test]
fn old_file_without_logo_seq_continues_from_rev() {
    // Fichier de J4 : `logo_seq` absent (0), révision 4 avec l'image présente.
    let persisted: Persisted = serde_json::from_str(
        r#"{"version":1,"settings":{"visual":{"logo_rev":4}},"last_source":null}"#,
    )
    .unwrap();
    assert_eq!(persisted.logo_seq, 0);
    let logo = MemoryLogoStore::default();
    logo.put(&png(64)).unwrap();
    let (_rig, mut c) = rig_with_logo(
        vec![system()],
        true,
        Box::new(|| Ok(verse(20.0))),
        persisted,
        LoadOutcome::Loaded,
        Duration::from_millis(50),
        logo,
    );
    assert_eq!(c.set_logo(&png(64)).unwrap().visual.logo_rev, 5);
}

#[test]
fn old_file_with_lost_logo_continues_from_rev() {
    // Fichier de J4 : `logo_seq` absent, révision 4, image disparue du disque.
    let persisted: Persisted = serde_json::from_str(
        r#"{"version":1,"settings":{"visual":{"logo_rev":4}},"last_source":null}"#,
    )
    .unwrap();
    let (_rig, mut c) = rig_with_logo(
        vec![system()],
        true,
        Box::new(|| Ok(verse(20.0))),
        persisted,
        LoadOutcome::Loaded,
        Duration::from_millis(50),
        MemoryLogoStore::default(),
    );
    assert_eq!(c.set_logo(&png(64)).unwrap().visual.logo_rev, 5);
}

#[test]
fn label_for_uses_known_sources() {
    let (rig, mut c) = idle_rig();
    c.list_sources().unwrap();
    assert_eq!(rig.lists.load(Ordering::SeqCst), 1);
    c.select_source(a()).unwrap();
    assert_eq!(
        rig.lists.load(Ordering::SeqCst),
        1,
        "le libellé doit venir de la liste déjà connue"
    );
    assert_eq!(c.snapshot().source_label.as_deref(), Some("A"));
}

#[test]
fn settings_are_saved_before_capture_stops() {
    // Capture lente à s'arrêter (le cas visé par le garde-fou de l'app, qui coupe le
    // processus après 2,5 s) : le dernier réglage doit déjà être sur le disque.
    let (rig, mut c) = rig_with(
        vec![system(), app("A.exe", true)],
        true,
        Box::new(|| Ok(verse(20.0).slow_stop(Duration::from_secs(3)))),
        Persisted::default(),
        LoadOutcome::Fresh,
        // Écriture regroupée bien plus longue que le test : seul l'arrêt peut l'avoir faite.
        Duration::from_secs(30),
    );
    c.select_source(a()).unwrap();
    c.update_settings(&SettingsPatch {
        analysis: Some(AnalysisPatch {
            smoothing: Some(0.9),
            ..Default::default()
        }),
        visual: None,
    });
    let stopping = std::thread::spawn(move || c.shutdown());
    assert!(
        wait_until(Duration::from_secs(1), || {
            rig.store
                .last()
                .is_some_and(|p| p.settings.analysis.smoothing == 0.9)
        }),
        "réglage non écrit avant l'arrêt de la capture"
    );
    stopping.join().unwrap().unwrap();
}
