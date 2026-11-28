//! Arrêt borné (J5) : la fenêtre fermée doit terminer le processus en moins de 3 s, même si
//! une étape bloque (capture, WebView2). Les réglages sont écrits au début de l'arrêt.

use std::time::Duration;

/// Délai au-delà duquel l'arrêt est abandonné et le processus terminé.
pub const SHUTDOWN_LIMIT: Duration = Duration::from_millis(2500);

/// Appelle `on_timeout` après `limit`, sauf si le processus s'est terminé avant.
pub fn arm(limit: Duration, on_timeout: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new()
        .name("psb-arret".into())
        .spawn(move || {
            std::thread::sleep(limit);
            on_timeout();
        });
}

/// Garde-fou armé au plus une fois : à la demande de fermeture (avant la destruction de la
/// fenêtre et de WebView2), puis de nouveau à la sortie sans effet.
pub struct Once {
    armed: std::sync::atomic::AtomicBool,
}

impl Once {
    pub const fn new() -> Self {
        Once {
            armed: std::sync::atomic::AtomicBool::new(false),
        }
    }

    pub fn arm(&self, limit: Duration, on_timeout: impl FnOnce() + Send + 'static) {
        if !self.armed.swap(true, std::sync::atomic::Ordering::SeqCst) {
            arm(limit, on_timeout);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    #[test]
    fn fires_after_the_limit() {
        let fired = Arc::new(AtomicBool::new(false));
        let f = fired.clone();
        let start = Instant::now();
        arm(Duration::from_millis(50), move || {
            f.store(true, Ordering::SeqCst)
        });
        assert!(!fired.load(Ordering::SeqCst), "trop tôt");
        while !fired.load(Ordering::SeqCst) && start.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(fired.load(Ordering::SeqCst));
        assert!(start.elapsed() >= Duration::from_millis(50));
    }

    #[test]
    fn arming_does_not_block_the_caller() {
        let start = Instant::now();
        arm(Duration::from_secs(5), || {});
        assert!(start.elapsed() < Duration::from_millis(100));
    }

    #[test]
    fn armed_once_even_if_asked_twice() {
        // Fermeture demandée (fenêtre), puis sortie (app) : un seul délai, celui du début.
        let once = Once::new();
        let fired = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        for _ in 0..3 {
            let f = fired.clone();
            once.arm(Duration::from_millis(20), move || {
                f.fetch_add(1, Ordering::SeqCst);
            });
        }
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(fired.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn limit_leaves_room_under_three_seconds() {
        assert!(SHUTDOWN_LIMIT < Duration::from_secs(3));
    }
}
