// Pas de console en version finale.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod journal;
mod notice;
mod window;

#[cfg(windows)]
mod commands;

#[cfg(not(windows))]
fn main() {
    eprintln!("PreShowBeat ne fonctionne que sous Windows pour l'instant.");
}

#[cfg(windows)]
fn main() {
    app::run();
}

#[cfg(windows)]
mod app {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use psb_control::{
        Controller, ControllerWorker, FileLogo, FileStore, Notice, Saver, WindowsPlatform, load,
    };
    use psb_server::ServerConfig;
    use tauri::{Emitter, Manager, RunEvent, WindowEvent};

    use crate::commands::{self, AppState};
    use crate::window::{MINIMIZED_EVENT, MinimizeTracker};
    use crate::{journal, notice};

    /// Origines de la WebView de l'app, autorisées sur `/ws` (UI de contrôle).
    const WEBVIEW_ORIGINS: &[&str] = &[
        "http://tauri.localhost",
        "https://tauri.localhost",
        "tauri://localhost",
    ];
    const NOTICE_EVENT: &str = "psb://notice";
    const SAVE_DELAY: Duration = Duration::from_millis(500);

    fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
        // Journal d'abord : tout ce qui suit peut y écrire. Sans journal, l'app démarre quand même.
        if let Ok(log_dir) = app.path().app_log_dir() {
            journal::init(&log_dir);
        }
        let build = psb_audio::windows_build();
        tracing::info!(
            "démarrage : PreShowBeat {}, Windows build {build}, capture par application {}",
            env!("CARGO_PKG_VERSION"),
            if psb_audio::supports_app_capture(build) {
                "prise en charge"
            } else {
                "non prise en charge"
            },
        );
        let dir = app.path().app_config_dir()?;
        let (persisted, outcome) = load(&FileStore::new(dir.clone()));
        let last_notice = Arc::new(Mutex::new(None));
        // Une seule image : écrite par le contrôleur, lue par le serveur.
        let logo = Arc::new(FileLogo::new(dir.clone()));
        let config = ServerConfig {
            allowed_origins: WEBVIEW_ORIGINS.iter().map(|o| o.to_string()).collect(),
            logo: Some(logo.clone()),
            ..ServerConfig::default()
        };
        let (worker, startup_error) = match tauri::async_runtime::block_on(psb_server::start(
            config,
            persisted.settings.clone(),
        )) {
            Ok(server) => {
                let handle = app.handle().clone();
                let last = last_notice.clone();
                let on_notice = Arc::new(move |n: Notice| {
                    journal::log_notice(&n);
                    let text = notice::text(&n);
                    if let Ok(mut l) = last.lock() {
                        *l = Some(text.clone());
                    }
                    let _ = handle.emit(NOTICE_EVENT, text);
                });
                let worker = ControllerWorker::spawn(Controller::new(
                    Arc::new(WindowsPlatform),
                    Arc::new(server),
                    logo,
                    persisted,
                    outcome,
                    Saver::spawn(Box::new(FileStore::new(dir)), SAVE_DELAY),
                    on_notice,
                ));
                // Relance de la dernière source, en tête du fil de commandes, sans retarder
                // l'affichage de la fenêtre. Un échec de capture est notifié par le contrôleur.
                drop(worker.call(|c| c.auto_start()));
                (Some(Arc::new(worker)), None)
            }
            Err(e) => {
                tracing::error!("serveur non démarré : {e}");
                (None, Some(e.to_string()))
            }
        };
        app.manage(AppState {
            worker,
            startup_error,
            last_notice,
        });
        Ok(())
    }

    /// Fermeture : commandes en cours terminées, capture arrêtée, réglages écrits, serveur
    /// arrêté.
    fn shutdown(app: &tauri::AppHandle) {
        let state = app.state::<AppState>();
        if let Some((_, server)) = state.worker.as_ref().and_then(|w| w.shutdown())
            && let Ok(server) = Arc::try_unwrap(server)
        {
            tauri::async_runtime::block_on(server.shutdown());
        }
    }

    pub fn run() {
        let app = tauri::Builder::default()
            .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.unminimize();
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }))
            .setup(setup)
            .on_window_event({
                // Fenêtre réduite : l'UI met son animation en pause (la page n'en est pas
                // prévenue par WebView2). La réduction arrive comme un redimensionnement.
                let tracker = Mutex::new(MinimizeTracker::default());
                move |window, event| {
                    if let WindowEvent::Resized(_) = event
                        && let Ok(minimized) = window.is_minimized()
                        && let Some(m) = tracker.lock().ok().and_then(|mut t| t.update(minimized))
                    {
                        let _ = window.emit(MINIMIZED_EVENT, m);
                    }
                }
            })
            .invoke_handler(tauri::generate_handler![
                commands::get_state,
                commands::list_sources,
                commands::select_source,
                commands::stop_capture,
                commands::update_settings,
                commands::set_logo,
                commands::clear_logo,
                commands::start_countdown,
                commands::reset_countdown,
                commands::quit,
                commands::open_log_dir,
            ])
            .build(tauri::generate_context!())
            .expect("initialisation de l'application");
        app.run(|app, event| {
            if let RunEvent::Exit = event {
                shutdown(app);
            }
        });
    }
}
