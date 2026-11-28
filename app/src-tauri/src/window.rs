//! Fenêtre réduite (J5) : WebView2 ne prévient pas la page quand la fenêtre est réduite
//! (`visibilitychange` ne part pas). L'app suit l'état et l'envoie à l'UI, qui met alors
//! en pause son animation et son WebSocket. Capture, serveur et OBS ne sont pas concernés.

/// Événement envoyé à l'UI, avec `true` (réduite) ou `false` (rouverte).
pub const MINIMIZED_EVENT: &str = "psb://minimized";

/// Ne laisse passer que les changements d'état.
#[derive(Default)]
pub struct MinimizeTracker {
    last: Option<bool>,
}

impl MinimizeTracker {
    /// La nouvelle valeur si elle diffère de la précédente (ou au premier appel).
    pub fn update(&mut self, minimized: bool) -> Option<bool> {
        if self.last == Some(minimized) {
            return None;
        }
        self.last = Some(minimized);
        Some(minimized)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_state_is_reported() {
        assert_eq!(MinimizeTracker::default().update(false), Some(false));
    }

    #[test]
    fn repeats_are_silent() {
        let mut t = MinimizeTracker::default();
        assert_eq!(t.update(true), Some(true));
        assert_eq!(t.update(true), None);
    }

    #[test]
    fn changes_are_reported() {
        let mut t = MinimizeTracker::default();
        t.update(true);
        assert_eq!(t.update(false), Some(false));
        assert_eq!(t.update(true), Some(true));
    }
}

/// Options de WebView2 de J5 : sans GPU, GPU et réseau dans le processus principal,
/// JavaScript sans compilation à la volée. Environ 95 Mo au lieu de 340.
pub const LEAN_BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-gpu --in-process-gpu --enable-features=NetworkServiceInProcess2 --js-flags=\"--lite-mode --max-semi-space-size=1\"";
/// Valeurs par défaut de Tauri, sans les options de J5.
pub const STANDARD_BROWSER_ARGS: &str =
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";
/// `PRESHOWBEAT_WEBVIEW=standard` : repli si les options de J5 posent problème sur une
/// machine (page blanche, plantage), sans recompiler.
pub const WEBVIEW_VAR: &str = "PRESHOWBEAT_WEBVIEW";

pub fn browser_args(var: Option<&str>) -> &'static str {
    match var.map(str::trim) {
        Some(v) if v.eq_ignore_ascii_case("standard") => STANDARD_BROWSER_ARGS,
        _ => LEAN_BROWSER_ARGS,
    }
}

#[cfg(test)]
mod args_tests {
    use super::*;

    #[test]
    fn lean_by_default() {
        assert_eq!(browser_args(None), LEAN_BROWSER_ARGS);
        assert_eq!(browser_args(Some("autre")), LEAN_BROWSER_ARGS);
    }

    #[test]
    fn standard_on_request() {
        assert_eq!(browser_args(Some("standard")), STANDARD_BROWSER_ARGS);
        assert_eq!(browser_args(Some(" Standard ")), STANDARD_BROWSER_ARGS);
    }

    #[test]
    fn lean_keeps_tauri_defaults_and_drops_gpu() {
        assert!(LEAN_BROWSER_ARGS.starts_with(STANDARD_BROWSER_ARGS));
        assert!(LEAN_BROWSER_ARGS.contains("--disable-gpu"));
        assert!(!STANDARD_BROWSER_ARGS.contains("--disable-gpu"));
        // Le tas JavaScript n'est pas plafonné : pas de page blanche par saturation.
        assert!(!LEAN_BROWSER_ARGS.contains("max-old-space-size"));
    }
}
