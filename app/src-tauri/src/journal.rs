//! Journal dans un fichier (J5) : diagnostiquer un problème sans console.
//!
//! `preshowbeat.log` dans le dossier de journaux de l'app. Rotation au démarrage (trois
//! fichiers gardés), 2 Mo au plus par lancement. Jamais de chemin du profil, de titre ou
//! d'artiste de morceau, ni de texte saisi par l'utilisateur.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use psb_control::Notice;

pub const LOG_NAME: &str = "preshowbeat.log";
/// Fichiers gardés : `preshowbeat.log`, `preshowbeat.1.log`, `preshowbeat.2.log`.
pub const KEEP: usize = 3;
pub const CAP_BYTES: u64 = 2 * 1024 * 1024;
pub const CAP_MARKER: &str = "… journal plafonné (2 Mo), lignes suivantes ignorées\n";
/// `PRESHOWBEAT_LOG=debug` : niveau de diagnostic.
pub const LEVEL_VAR: &str = "PRESHOWBEAT_LOG";

fn file_at(dir: &Path, index: usize) -> PathBuf {
    if index == 0 {
        dir.join(LOG_NAME)
    } else {
        dir.join(format!("preshowbeat.{index}.log"))
    }
}

/// Décale les journaux précédents ; le plus ancien est remplacé. Crée le dossier.
pub fn rotate(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for i in (1..KEEP).rev() {
        let from = file_at(dir, i - 1);
        if from.exists() {
            std::fs::rename(from, file_at(dir, i))?;
        }
    }
    Ok(())
}

/// Écrit jusqu'à `cap` octets, puis une seule ligne d'avertissement, puis plus rien.
/// Ne renvoie jamais d'erreur une fois plafonné : le journal ne doit rien bloquer.
pub struct CappedWriter<W: Write> {
    inner: W,
    written: u64,
    cap: u64,
    capped: bool,
}

impl<W: Write> CappedWriter<W> {
    pub fn new(inner: W, cap: u64) -> Self {
        CappedWriter {
            inner,
            written: 0,
            cap,
            capped: false,
        }
    }
}

impl<W: Write> Write for CappedWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.capped {
            return Ok(buf.len());
        }
        if self.written + buf.len() as u64 > self.cap {
            self.capped = true;
            let _ = self.inner.write_all(CAP_MARKER.as_bytes());
            let _ = self.inner.flush();
            return Ok(buf.len());
        }
        self.inner.write_all(buf)?;
        self.written += buf.len() as u64;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// Rotation, ouverture et abonné `tracing`. Vrai si le journal est actif ; toute erreur
/// (dossier impossible à écrire, disque plein) laisse l'app démarrer sans journal.
pub fn init(dir: &Path) -> bool {
    if rotate(dir).is_err() {
        return false;
    }
    let Ok(file) = File::create(file_at(dir, 0)) else {
        return false;
    };
    let level = match std::env::var(LEVEL_VAR).as_deref() {
        Ok("debug") => tracing::Level::DEBUG,
        _ => tracing::Level::INFO,
    };
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(level)
        .with_writer(std::sync::Mutex::new(CappedWriter::new(file, CAP_BYTES)))
        .try_init()
        .is_ok()
}

/// Ligne de journal d'une notice. Le changement de morceau ne nomme ni le titre ni
/// l'artiste : un journal peut être joint à un rapport de bug.
pub fn notice_line(n: &Notice) -> String {
    match n {
        Notice::TrackChanged { .. } => "changement de morceau".into(),
        other => crate::notice::text(other),
    }
}

pub fn log_notice(n: &Notice) {
    let line = notice_line(n);
    match n {
        Notice::TrackChanged { .. } => tracing::info!("{line}"),
        _ => tracing::warn!("{line}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("psb-journal-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn rotation_keeps_three_files() {
        let dir = temp_dir("rotation");
        for launch in 0..4 {
            rotate(&dir).unwrap();
            std::fs::write(dir.join(LOG_NAME), format!("lancement {launch}")).unwrap();
        }
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
        assert_eq!(read("preshowbeat.log"), "lancement 3");
        assert_eq!(read("preshowbeat.1.log"), "lancement 2");
        assert_eq!(read("preshowbeat.2.log"), "lancement 1");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_creates_missing_dir() {
        let dir = temp_dir("missing").join("logs");
        rotate(&dir).unwrap();
        assert!(dir.is_dir());
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn capped_writer_stops_with_one_marker() {
        let mut w = CappedWriter::new(Vec::new(), 100);
        for _ in 0..10 {
            assert_eq!(w.write(&[b'x'; 30]).unwrap(), 30);
        }
        let out = String::from_utf8(w.inner).unwrap();
        assert_eq!(out.matches(CAP_MARKER).count(), 1, "{out}");
        assert!(out.len() <= 100 + CAP_MARKER.len());
        assert!(out.starts_with(&"x".repeat(90)));
    }

    #[test]
    fn init_on_unwritable_dir_returns_false() {
        // Un fichier à la place du dossier : impossible d'y créer le journal.
        let blocker = temp_dir("blocked");
        std::fs::write(&blocker, b"pas un dossier").unwrap();
        assert!(!init(&blocker));
        let _ = std::fs::remove_file(&blocker);
    }

    #[test]
    fn track_change_is_logged_without_title() {
        let line = notice_line(&Notice::TrackChanged {
            title: "Secret".into(),
            artist: "Moi".into(),
        });
        assert!(!line.contains("Secret") && !line.contains("Moi"), "{line}");
        assert!(!line.is_empty());
    }

    #[test]
    fn other_notices_keep_their_text() {
        let n = Notice::CaptureFailed("source introuvable".into());
        assert_eq!(notice_line(&n), crate::notice::text(&n));
    }
}
