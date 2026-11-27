// Squelette : affiche l'état renvoyé par l'app (remplacé par l'UI de contrôle).

interface TauriGlobal {
  core: { invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> };
}

const tauri = (window as unknown as { __TAURI__: TauriGlobal }).__TAURI__;
const out = document.querySelector<HTMLPreElement>("#state")!;
tauri.core
  .invoke<unknown>("get_state")
  .then((s) => (out.textContent = JSON.stringify(s, null, 2)))
  .catch((e) => (out.textContent = String(e)));
