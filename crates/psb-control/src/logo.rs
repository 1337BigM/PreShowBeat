//! Image centrale de l'overlay : copie PNG réduite (512×512 côté UI) gardée dans le
//! dossier de configuration de l'app, servie par `/user/logo`.

use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use psb_server::LogoSource;

/// Taille maximale acceptée (une image 512×512 en PNG pèse bien moins).
pub const MAX_LOGO_BYTES: usize = 2 * 1024 * 1024;

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

pub fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(&PNG_SIGNATURE)
}

/// Stockage de l'image : fichier en production, mémoire en test.
pub trait LogoStore: LogoSource {
    fn put(&self, png: &[u8]) -> io::Result<()>;
    /// Sans erreur si aucune image n'est enregistrée.
    fn remove(&self) -> io::Result<()>;
    fn exists(&self) -> bool;
}

/// `logo.png` dans un dossier ; écriture dans un fichier temporaire puis renommage.
pub struct FileLogo {
    dir: PathBuf,
}

impl FileLogo {
    pub fn new(dir: PathBuf) -> Self {
        FileLogo { dir }
    }

    fn file(&self) -> PathBuf {
        self.dir.join("logo.png")
    }
}

impl LogoSource for FileLogo {
    fn get(&self) -> Option<Vec<u8>> {
        std::fs::read(self.file()).ok()
    }
}

impl LogoStore for FileLogo {
    fn put(&self, png: &[u8]) -> io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let tmp = self.dir.join("logo.png.tmp");
        crate::persist::write_synced(&tmp, png)?;
        std::fs::rename(&tmp, self.file())
    }

    fn remove(&self) -> io::Result<()> {
        match std::fs::remove_file(self.file()) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    fn exists(&self) -> bool {
        self.file().is_file()
    }
}

/// Image en mémoire, partagée entre ses clones (tests).
#[derive(Clone, Default)]
pub struct MemoryLogoStore(Arc<Mutex<Option<Vec<u8>>>>);

impl LogoSource for MemoryLogoStore {
    fn get(&self) -> Option<Vec<u8>> {
        self.0.lock().expect("verrou de l'image").clone()
    }
}

impl LogoStore for MemoryLogoStore {
    fn put(&self, png: &[u8]) -> io::Result<()> {
        *self.0.lock().expect("verrou de l'image") = Some(png.to_vec());
        Ok(())
    }

    fn remove(&self) -> io::Result<()> {
        *self.0.lock().expect("verrou de l'image") = None;
        Ok(())
    }

    fn exists(&self) -> bool {
        self.0.lock().expect("verrou de l'image").is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_logo_put_remove_roundtrip() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("psb-logo-{}-{nanos}", std::process::id()));
        let logo = FileLogo::new(dir.clone());
        assert!(!logo.exists());
        assert_eq!(logo.get(), None);
        logo.put(&[1, 2, 3]).unwrap();
        assert!(logo.exists());
        assert_eq!(logo.get(), Some(vec![1, 2, 3]));
        logo.put(&[4]).unwrap();
        assert_eq!(logo.get(), Some(vec![4]));
        logo.remove().unwrap();
        assert_eq!(logo.get(), None);
        logo.remove().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn png_signature_is_checked() {
        assert!(is_png(&PNG_SIGNATURE));
        assert!(!is_png(b"GIF89a"));
        assert!(!is_png(&[]));
    }
}
