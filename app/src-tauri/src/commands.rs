//! Commandes appelées par l'UI (`invoke`). Le travail bloquant (capture, arrêt du moteur)
//! passe par `spawn_blocking` ; les erreurs sont rendues en texte, sans chemin.

use std::sync::{Arc, Mutex};

use psb_audio::SourceId;
use psb_control::{Controller, Snapshot, SourceView};
use psb_core::{Settings, SettingsPatch};
use serde::Serialize;
use tauri::{AppHandle, State};

pub type SharedController = Arc<Mutex<Option<Controller>>>;

pub struct AppState {
    pub controller: SharedController,
    /// Erreur fatale au démarrage (aucun port libre…), affichée par l'UI.
    pub startup_error: Option<String>,
    /// Dernière notification, pour l'UI qui se connecte après coup.
    pub last_notice: Arc<Mutex<Option<String>>>,
}

#[derive(Serialize)]
pub struct UiState {
    snapshot: Option<Snapshot>,
    startup_error: Option<String>,
    last_notice: Option<String>,
}

async fn with_controller<T, F>(state: &AppState, f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&mut Controller) -> Result<T, String> + Send + 'static,
{
    let ctl = state.controller.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut guard = ctl
            .lock()
            .map_err(|_| "état de l'application bloqué".to_string())?;
        let c = guard
            .as_mut()
            .ok_or_else(|| "application non démarrée".to_string())?;
        f(c)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_state(state: State<'_, AppState>) -> Result<UiState, String> {
    let snapshot = if state.startup_error.is_some() {
        None
    } else {
        Some(with_controller(&state, |c| Ok(c.snapshot())).await?)
    };
    Ok(UiState {
        snapshot,
        startup_error: state.startup_error.clone(),
        last_notice: state.last_notice.lock().ok().and_then(|n| n.clone()),
    })
}

#[tauri::command]
pub async fn list_sources(state: State<'_, AppState>) -> Result<Vec<SourceView>, String> {
    with_controller(&state, |c| c.list_sources().map_err(|e| e.to_string())).await
}

#[tauri::command]
pub async fn select_source(state: State<'_, AppState>, source: String) -> Result<Snapshot, String> {
    with_controller(&state, move |c| {
        c.select_source(SourceId::parse(&source))
            .map_err(|e| e.to_string())?;
        Ok(c.snapshot())
    })
    .await
}

#[tauri::command]
pub async fn stop_capture(state: State<'_, AppState>) -> Result<Snapshot, String> {
    with_controller(&state, |c| {
        c.stop_capture().map_err(|e| e.to_string())?;
        Ok(c.snapshot())
    })
    .await
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, AppState>,
    patch: SettingsPatch,
) -> Result<Settings, String> {
    with_controller(&state, move |c| Ok(c.update_settings(&patch))).await
}

#[tauri::command]
pub fn quit(app: AppHandle) {
    app.exit(0);
}
