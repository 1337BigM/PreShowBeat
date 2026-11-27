//! Fil de commandes du contrôleur : les commandes de l'UI s'exécutent une à une, dans leur
//! ordre d'arrivée, sur un thread dédié. Seul le dernier changement de source demandé est
//! appliqué : des clics rapprochés ne laissent pas une capture différente de l'affichage.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use psb_audio::SourceId;
use psb_server::ServerHandle;

use crate::controller::{ControlError, Controller, Snapshot};

type Job = Box<dyn FnOnce(&mut Controller) + Send>;

pub struct ControllerWorker {
    tx: Mutex<Option<Sender<Job>>>,
    thread: Mutex<Option<JoinHandle<Controller>>>,
    /// Numéro du dernier changement de source demandé.
    latest_select: Arc<AtomicU64>,
}

impl ControllerWorker {
    pub fn spawn(controller: Controller) -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        let thread = std::thread::Builder::new()
            .name("psb-control".into())
            .spawn(move || {
                let mut c = controller;
                for job in rx {
                    job(&mut c);
                }
                c
            })
            .expect("création du thread de commandes");
        ControllerWorker {
            tx: Mutex::new(Some(tx)),
            thread: Mutex::new(Some(thread)),
            latest_select: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Exécute `f` après les commandes déjà reçues. Après l'arrêt, le récepteur est vide
    /// (son `recv` échoue).
    pub fn call<T, F>(&self, f: F) -> Receiver<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Controller) -> T + Send + 'static,
    {
        let (done, rx) = mpsc::channel();
        let job: Job = Box::new(move |c| {
            let _ = done.send(f(c));
        });
        if let Some(tx) = self.tx.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = tx.send(job);
        }
        rx
    }

    /// Change de source, sauf si un changement plus récent a été demandé entre-temps :
    /// celui-ci est alors sauté, et l'état courant est renvoyé.
    pub fn select_source(&self, id: SourceId) -> Receiver<Result<Snapshot, ControlError>> {
        let ticket = self.latest_select.fetch_add(1, Ordering::SeqCst) + 1;
        let latest = self.latest_select.clone();
        self.call(move |c| {
            if latest.load(Ordering::SeqCst) == ticket {
                c.select_source(id)?;
            }
            Ok(c.snapshot())
        })
    }

    /// Termine les commandes reçues, puis arrête le contrôleur. Renvoie le serveur pour que
    /// l'appelant l'arrête ; `None` si l'arrêt a déjà eu lieu.
    pub fn shutdown(&self) -> Option<(Result<(), ControlError>, Arc<ServerHandle>)> {
        drop(self.tx.lock().unwrap_or_else(|e| e.into_inner()).take());
        let thread = self
            .thread
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()?;
        let c = thread.join().ok()?;
        let server = c.server();
        Some((c.shutdown(), server))
    }
}
