// Accès typé aux commandes et événements de l'app (objet global `window.__TAURI__`).

import type { Settings } from "../../../overlay/src/protocol.ts";
import type { SettingsPatch } from "./labels.ts";

export type CaptureState = "stopped" | "starting" | "running" | "lost";

export interface Snapshot {
  settings: Settings;
  source: string | null;
  source_label: string | null;
  capture: CaptureState;
  overlay_url: string;
  app_capture_supported: boolean;
}

export interface UiState {
  snapshot: Snapshot | null;
  startup_error: string | null;
  last_notice: string | null;
}

export interface SourceView {
  id: string;
  label: string;
  active: boolean;
}

interface TauriGlobal {
  core: { invoke<T>(cmd: string, args?: Record<string, unknown> | Uint8Array): Promise<T> };
  event: { listen<T>(event: string, cb: (e: { payload: T }) => void): Promise<() => void> };
}

const tauri = (): TauriGlobal => (window as unknown as { __TAURI__: TauriGlobal }).__TAURI__;

export const getState = () => tauri().core.invoke<UiState>("get_state");
export const listSources = () => tauri().core.invoke<SourceView[]>("list_sources");
export const selectSource = (source: string) => tauri().core.invoke<Snapshot>("select_source", { source });
export const stopCapture = () => tauri().core.invoke<Snapshot>("stop_capture");
export const updateSettings = (patch: SettingsPatch) => tauri().core.invoke<Settings>("update_settings", { patch });
export const quit = () => tauri().core.invoke<void>("quit");
export const openLogDir = () => tauri().core.invoke<void>("open_log_dir");
export const onNotice = (cb: (text: string) => void) =>
  tauri().event.listen<string>("psb://notice", (e) => cb(e.payload));
/** Fenêtre réduite (`true`) ou rouverte (`false`) : envoyé par l'app, WebView2 ne le dit pas à la page. */
export const onMinimized = (cb: (minimized: boolean) => void) =>
  tauri().event.listen<boolean>("psb://minimized", (e) => cb(e.payload));
/** PNG déjà réduit, envoyé en corps binaire. */
export const setLogo = (png: Uint8Array) => tauri().core.invoke<Settings>("set_logo", png);
export const clearLogo = () => tauri().core.invoke<Settings>("clear_logo");
export const startCountdown = () => tauri().core.invoke<void>("start_countdown");
export const resetCountdown = () => tauri().core.invoke<void>("reset_countdown");
