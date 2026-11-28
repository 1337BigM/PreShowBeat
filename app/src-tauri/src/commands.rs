//! Commandes appelées par l'UI (`invoke`). Elles passent toutes par le fil de commandes du
//! contrôleur (ordre d'arrivée, dernier changement de source seul appliqué) ; les erreurs
//! sont rendues en texte, sans chemin.

use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

use psb_audio::SourceId;
use psb_control::{ControllerWorker, Snapshot, SourceView};
use psb_core::{Settings, SettingsPatch};
use serde::Serialize;
use tauri::{AppHandle, State};

pub struct AppState {
    /// `None` si le serveur n'a pas pu démarrer.
    pub worker: Option<Arc<ControllerWorker>>,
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

fn worker(state: &AppState) -> Result<&ControllerWorker, String> {
    state
        .worker
        .as_deref()
        .ok_or_else(|| "application non démarrée".to_string())
}

/// Attend le résultat d'une commande sans bloquer le runtime asynchrone.
async fn wait<T: Send + 'static>(rx: Receiver<T>) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || rx.recv())
        .await
        .map_err(|e| e.to_string())?
        .map_err(|_| "application en cours d'arrêt".to_string())
}

#[tauri::command]
pub async fn get_state(state: State<'_, AppState>) -> Result<UiState, String> {
    let snapshot = match &state.worker {
        Some(w) => Some(wait(w.call(|c| c.snapshot())).await?),
        None => None,
    };
    Ok(UiState {
        snapshot,
        startup_error: state.startup_error.clone(),
        last_notice: state.last_notice.lock().ok().and_then(|n| n.clone()),
    })
}

#[tauri::command]
pub async fn list_sources(state: State<'_, AppState>) -> Result<Vec<SourceView>, String> {
    wait(worker(&state)?.call(|c| c.list_sources()))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn select_source(state: State<'_, AppState>, source: String) -> Result<Snapshot, String> {
    wait(worker(&state)?.select_source(SourceId::parse(&source)))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn stop_capture(state: State<'_, AppState>) -> Result<Snapshot, String> {
    let rx = worker(&state)?.call(|c| c.stop_capture().map(|()| c.snapshot()));
    wait(rx).await?.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, AppState>,
    patch: SettingsPatch,
) -> Result<Settings, String> {
    wait(worker(&state)?.call(move |c| c.update_settings(&patch))).await
}

#[tauri::command]
pub fn quit(app: AppHandle) {
    app.exit(0);
}

/// Ouvre l'Explorateur sur le dossier des journaux (aucun chemin renvoyé à l'UI).
#[tauri::command]
pub fn open_log_dir(app: AppHandle) -> Result<(), String> {
    use tauri::Manager;
    let dir = app
        .path()
        .app_log_dir()
        .map_err(|_| "dossier des journaux introuvable".to_string())?;
    std::fs::create_dir_all(&dir).map_err(|_| "dossier des journaux inaccessible".to_string())?;
    // explorer.exe renvoie un code non nul même quand il réussit : seul le lancement compte.
    std::process::Command::new("explorer.exe")
        .arg(&dir)
        .spawn()
        .map(|_| ())
        .map_err(|_| "ouverture du dossier des journaux impossible".to_string())
}

/// Image centrale : corps binaire de l'`invoke` (PNG déjà réduit à 512×512 par l'UI).
#[tauri::command]
pub async fn set_logo(
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<Settings, String> {
    let tauri::ipc::InvokeBody::Raw(png) = request.body() else {
        return Err("image attendue".into());
    };
    let png = png.clone();
    wait(worker(&state)?.call(move |c| c.set_logo(&png)))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn clear_logo(state: State<'_, AppState>) -> Result<Settings, String> {
    wait(worker(&state)?.call(|c| c.clear_logo()))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn start_countdown(state: State<'_, AppState>) -> Result<(), String> {
    wait(worker(&state)?.call(|c| c.start_countdown())).await
}

#[tauri::command]
pub async fn reset_countdown(state: State<'_, AppState>) -> Result<(), String> {
    wait(worker(&state)?.call(|c| c.reset_countdown())).await
}
