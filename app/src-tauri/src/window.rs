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
