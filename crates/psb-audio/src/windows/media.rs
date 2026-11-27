//! Sessions média système (titre, artiste, état) par sondage toutes les 250 ms.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};

use super::init_com;
use crate::logic::{MediaSnapshot, TrackTracker, media_session_matches};
use crate::types::{AudioError, MediaEvent, MediaEvents};

const POLL_EVERY: Duration = Duration::from_millis(250);

fn snapshot(s: &Session) -> windows::core::Result<MediaSnapshot> {
    let app_id = s.SourceAppUserModelId()?.to_string();
    let props = s.TryGetMediaPropertiesAsync()?.join()?;
    let playing = s.GetPlaybackInfo()?.PlaybackStatus()? == PlaybackStatus::Playing;
    Ok(MediaSnapshot {
        app_id,
        title: props.Title()?.to_string(),
        artist: props.Artist()?.to_string(),
        playing,
    })
}

/// Session de l'application cible, sinon la seule session en lecture.
fn pick(manager: &Manager, target: Option<&str>) -> Option<MediaSnapshot> {
    let sessions = manager.GetSessions().ok()?;
    let mut all = Vec::new();
    for i in 0..sessions.Size().ok()? {
        if let Ok(snap) = sessions.GetAt(i).and_then(|s| snapshot(&s)) {
            all.push(snap);
        }
    }
    if let Some(exe) = target
        && let Some(found) = all.iter().find(|s| media_session_matches(&s.app_id, exe))
    {
        return Some(found.clone());
    }
    let mut playing = all.into_iter().filter(|s| s.playing);
    match (playing.next(), playing.next()) {
        (Some(only), None) => Some(only),
        _ => None,
    }
}

fn run(target: Option<String>, stop: Arc<AtomicBool>, mut sink: Box<dyn FnMut(MediaEvent) + Send>) {
    init_com();
    let manager = match Manager::RequestAsync().and_then(|op| op.join()) {
        Ok(m) => m,
        Err(e) => {
            tracing::warn!("sessions média indisponibles : {e}");
            return;
        }
    };
    let mut tracker = TrackTracker::new();
    while !stop.load(Ordering::Relaxed) {
        if let Some(snap) = pick(&manager, target.as_deref())
            && let Some(event) = tracker.observe(&snap)
        {
            sink(event);
        }
        std::thread::sleep(POLL_EVERY);
    }
}

/// Suivi des morceaux via les sessions média de Windows.
pub struct SystemMediaEvents {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl SystemMediaEvents {
    pub fn new() -> Result<Self, AudioError> {
        Ok(SystemMediaEvents {
            stop: Arc::new(AtomicBool::new(false)),
            thread: None,
        })
    }
}

impl MediaEvents for SystemMediaEvents {
    fn subscribe(
        &mut self,
        target_exe: Option<String>,
        sink: Box<dyn FnMut(MediaEvent) + Send>,
    ) -> Result<(), AudioError> {
        self.unsubscribe();
        self.stop = Arc::new(AtomicBool::new(false));
        let stop = self.stop.clone();
        self.thread = Some(
            std::thread::Builder::new()
                .name("psb-media".into())
                .spawn(move || run(target_exe, stop, sink))
                .map_err(|e| AudioError::Os(e.to_string()))?,
        );
        Ok(())
    }

    fn unsubscribe(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for SystemMediaEvents {
    fn drop(&mut self) {
        self.unsubscribe();
    }
}
