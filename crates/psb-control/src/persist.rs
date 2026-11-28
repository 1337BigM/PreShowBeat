//! Persistance des réglages : `settings.json` dans le dossier de config de l'app,
//! derrière un trait (spec § 7.3), avec écriture regroupée et atomique.

use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use psb_audio::SourceId;
use psb_core::Settings;
use serde::{Deserialize, Serialize};

pub const PERSIST_VERSION: u32 = 1;

/// Contenu de `settings.json`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Persisted {
    pub version: u32,
    pub settings: Settings,
    /// Dernière source choisie, désignée par nom d'exécutable ou de sortie.
    pub last_source: Option<SourceId>,
    /// Dernière révision d'image attribuée : elle ne redescend jamais, même après un
    /// retrait (révision 0), pour qu'un client lent ne garde pas l'ancienne image.
    pub logo_seq: u32,
}

impl Default for Persisted {
    fn default() -> Self {
        Persisted {
            version: PERSIST_VERSION,
            settings: Settings::default(),
            last_source: None,
            logo_seq: 0,
        }
    }
}

/// Stockage brut des réglages (fichier en production, mémoire en test).
pub trait SettingsStore: Send + 'static {
    /// `None` si rien n'a encore été enregistré.
    fn load(&self) -> io::Result<Option<Vec<u8>>>;
    fn save(&self, bytes: &[u8]) -> io::Result<()>;
    /// Met de côté un contenu illisible pour ne pas l'écraser.
    fn backup_corrupt(&self) -> io::Result<()>;
}

#[derive(Debug, PartialEq)]
pub enum LoadOutcome {
    /// Rien d'enregistré : valeurs par défaut.
    Fresh,
    Loaded,
    /// Contenu invalide : valeurs par défaut, contenu mis de côté.
    Recovered,
    /// Fichier présent mais impossible à lire : valeurs par défaut pour la session, sans
    /// jamais écraser le fichier.
    Unreadable,
}

/// Charge les réglages ; ne renvoie jamais d'erreur, l'app doit toujours démarrer.
pub fn load(store: &dyn SettingsStore) -> (Persisted, LoadOutcome) {
    match store.load() {
        Ok(None) => (Persisted::default(), LoadOutcome::Fresh),
        Ok(Some(bytes)) => match serde_json::from_slice::<Persisted>(&bytes) {
            Ok(mut p) => {
                p.settings = p.settings.validated();
                // Contenu ramené au format courant : il sera réécrit sous ce numéro.
                p.version = PERSIST_VERSION;
                (p, LoadOutcome::Loaded)
            }
            Err(_) => {
                let _ = store.backup_corrupt();
                (Persisted::default(), LoadOutcome::Recovered)
            }
        },
        Err(_) => (Persisted::default(), LoadOutcome::Unreadable),
    }
}

/// `settings.json` dans un dossier ; écriture dans un fichier temporaire puis renommage.
pub struct FileStore {
    dir: PathBuf,
}

impl FileStore {
    pub fn new(dir: PathBuf) -> Self {
        FileStore { dir }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }
}

impl SettingsStore for FileStore {
    fn load(&self) -> io::Result<Option<Vec<u8>>> {
        match std::fs::read(self.file("settings.json")) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn save(&self, bytes: &[u8]) -> io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let tmp = self.file("settings.json.tmp");
        write_synced(&tmp, bytes)?;
        std::fs::rename(&tmp, self.file("settings.json"))
    }

    fn backup_corrupt(&self) -> io::Result<()> {
        std::fs::rename(self.file("settings.json"), self.file("settings.json.bak"))
    }
}

#[derive(Default)]
struct MemState {
    bytes: Option<Vec<u8>>,
    writes: usize,
    backed_up: bool,
}

/// Stockage en mémoire, observable (tests).
#[derive(Clone, Default)]
pub struct MemoryStore(Arc<Mutex<MemState>>);

impl MemoryStore {
    pub fn with(bytes: Option<&[u8]>) -> Self {
        MemoryStore(Arc::new(Mutex::new(MemState {
            bytes: bytes.map(<[u8]>::to_vec),
            ..MemState::default()
        })))
    }

    pub fn writes(&self) -> usize {
        self.0.lock().expect("verrou du stockage").writes
    }

    /// Dernier contenu écrit, relu.
    pub fn last(&self) -> Option<Persisted> {
        let s = self.0.lock().expect("verrou du stockage");
        (s.writes > 0)
            .then(|| {
                s.bytes
                    .as_deref()
                    .and_then(|b| serde_json::from_slice(b).ok())
            })
            .flatten()
    }

    pub fn backed_up(&self) -> bool {
        self.0.lock().expect("verrou du stockage").backed_up
    }
}

impl SettingsStore for MemoryStore {
    fn load(&self) -> io::Result<Option<Vec<u8>>> {
        Ok(self.0.lock().expect("verrou du stockage").bytes.clone())
    }

    fn save(&self, bytes: &[u8]) -> io::Result<()> {
        let mut s = self.0.lock().expect("verrou du stockage");
        s.bytes = Some(bytes.to_vec());
        s.writes += 1;
        Ok(())
    }

    fn backup_corrupt(&self) -> io::Result<()> {
        let mut s = self.0.lock().expect("verrou du stockage");
        s.bytes = None;
        s.backed_up = true;
        Ok(())
    }
}

enum SaveMsg {
    Save(Persisted),
    Finish,
}

/// Écriture regroupée : seule la dernière valeur est écrite, `delay` après le dernier
/// changement.
pub struct Saver {
    tx: Sender<SaveMsg>,
    thread: Option<JoinHandle<io::Result<()>>>,
}

impl Saver {
    pub fn spawn(store: Box<dyn SettingsStore>, delay: Duration) -> Saver {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("psb-save".into())
            .spawn(move || save_loop(store, delay, rx))
            .expect("création du thread d'enregistrement");
        Saver {
            tx,
            thread: Some(thread),
        }
    }

    pub fn save(&self, p: Persisted) {
        let _ = self.tx.send(SaveMsg::Save(p));
    }

    /// Écrit ce qui est en attente, joint le thread ; renvoie la dernière erreur d'écriture.
    pub fn finish(&mut self) -> io::Result<()> {
        let _ = self.tx.send(SaveMsg::Finish);
        match self.thread.take().map(JoinHandle::join) {
            Some(Ok(r)) => r,
            Some(Err(_)) => Err(io::Error::other("thread d'enregistrement interrompu")),
            None => Ok(()),
        }
    }
}

fn save_loop(
    store: Box<dyn SettingsStore>,
    delay: Duration,
    rx: Receiver<SaveMsg>,
) -> io::Result<()> {
    let mut pending: Option<(Persisted, Instant)> = None;
    let mut last_error = None;
    let mut write = |p: &Persisted| {
        let r = serde_json::to_vec_pretty(p)
            .map_err(io::Error::other)
            .and_then(|b| store.save(&b));
        if let Err(e) = r {
            last_error = Some(e);
        }
    };
    loop {
        let msg = match &pending {
            Some((_, due)) => rx.recv_timeout(due.saturating_duration_since(Instant::now())),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match msg {
            Ok(SaveMsg::Save(p)) => pending = Some((p, Instant::now() + delay)),
            Err(RecvTimeoutError::Timeout) => {
                if let Some((p, _)) = pending.take() {
                    write(&p);
                }
            }
            Ok(SaveMsg::Finish) | Err(RecvTimeoutError::Disconnected) => {
                if let Some((p, _)) = pending.take() {
                    write(&p);
                }
                break;
            }
        }
    }
    match last_error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Écrit `bytes` puis vide le fichier sur le disque avant de rendre la main : un renommage
/// qui suit ne publie jamais un fichier vide ou tronqué après une coupure de courant.
pub fn write_synced(path: &std::path::Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}
