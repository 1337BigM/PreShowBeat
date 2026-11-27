//! Logique pure de capture : sources, PID racine, suivi des morceaux, ré-attache.
//! Aucun appel système : testable sur tous les OS.

use crate::types::{MediaEvent, SourceId, SourceInfo, exe_stem};

/// Build Windows minimal pour la capture par application.
pub const MIN_APP_CAPTURE_BUILD: u32 = 20348;

/// Processus système qui portent des sessions audio sans être des sources à capter.
const SYSTEM_AUDIO_PROCESSES: &[&str] = &["audiodg.exe"];

/// Entrée de la table des processus.
#[derive(Clone, Debug)]
pub struct ProcEntry {
    pub pid: u32,
    pub parent: Option<u32>,
    pub exe: String,
}

fn find(procs: &[ProcEntry], pid: u32) -> Option<&ProcEntry> {
    procs.iter().find(|p| p.pid == pid)
}

/// Remonte les parents tant qu'ils ont le même exécutable (casse ignorée).
pub fn root_pid(procs: &[ProcEntry], pid: u32) -> u32 {
    let Some(start) = find(procs, pid) else {
        return pid;
    };
    let mut cur = start;
    // Borne de sécurité contre une table de processus cyclique.
    for _ in 0..procs.len() {
        match cur.parent.and_then(|pp| find(procs, pp)) {
            Some(parent) if parent.exe.eq_ignore_ascii_case(&start.exe) => cur = parent,
            _ => break,
        }
    }
    cur.pid
}

/// PID racines distincts des processus de cet exécutable, triés (ordre indépendant
/// de celui de la table des processus).
pub fn find_targets(procs: &[ProcEntry], exe: &str) -> Vec<u32> {
    let mut roots: Vec<u32> = procs
        .iter()
        .filter(|p| p.exe.eq_ignore_ascii_case(exe))
        .map(|p| root_pid(procs, p.pid))
        .collect();
    roots.sort_unstable();
    roots.dedup();
    roots
}

/// PID racine d'un processus de cet exécutable (le plus petit s'il y en a plusieurs).
pub fn find_target(procs: &[ProcEntry], exe: &str) -> Option<u32> {
    find_targets(procs, exe).first().copied()
}

/// Sources applications à partir des sessions audio `(pid, active)` de toutes les sorties :
/// dédoublonnées par exécutable racine, PID 0, processus inconnus et moteur audio exclus,
/// actives d'abord puis par libellé.
pub fn sources_from_sessions(sessions: &[(u32, bool)], procs: &[ProcEntry]) -> Vec<SourceInfo> {
    let mut out: Vec<SourceInfo> = Vec::new();
    for &(pid, active) in sessions {
        if pid == 0 || find(procs, pid).is_none() {
            continue;
        }
        let Some(root) = find(procs, root_pid(procs, pid)) else {
            continue;
        };
        let exe = root.exe.clone();
        if SYSTEM_AUDIO_PROCESSES
            .iter()
            .any(|x| x.eq_ignore_ascii_case(&exe))
        {
            continue;
        }
        match out
            .iter_mut()
            .find(|s| matches!(&s.id, SourceId::App { exe: e } if e.eq_ignore_ascii_case(&exe)))
        {
            Some(existing) => existing.active |= active,
            None => out.push(SourceInfo {
                label: exe_stem(&exe).to_string(),
                id: SourceId::App { exe },
                active,
            }),
        }
    }
    out.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
    });
    out
}

/// Vrai si l'identifiant de session média appartient à cet exécutable :
/// radical de l'exe (sans `.exe`) contenu dans l'identifiant, casse ignorée.
pub fn media_session_matches(app_id: &str, exe: &str) -> bool {
    let stem = exe_stem(exe).to_lowercase();
    !stem.is_empty() && app_id.to_lowercase().contains(&stem)
}

/// État observé d'une session média.
#[derive(Clone, Debug)]
pub struct MediaSnapshot {
    pub app_id: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
}

/// Transforme des instantanés successifs d'une session en événements.
/// Le premier instantané sert de référence ; les titres vides (pubs, transitions)
/// sont ignorés ; le retour d'un même titre n'est pas un changement.
#[derive(Default)]
pub struct TrackTracker {
    initialized: bool,
    last_title: String,
    last_artist: String,
    playing: bool,
}

impl TrackTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn observe(&mut self, s: &MediaSnapshot) -> Option<MediaEvent> {
        if !self.initialized {
            self.initialized = true;
            self.playing = s.playing;
            if !s.title.is_empty() {
                self.last_title = s.title.clone();
                self.last_artist = s.artist.clone();
            }
            return None;
        }
        if !s.title.is_empty() && (s.title != self.last_title || s.artist != self.last_artist) {
            self.last_title = s.title.clone();
            self.last_artist = s.artist.clone();
            self.playing = s.playing;
            return Some(MediaEvent::TrackChanged {
                app_id: s.app_id.clone(),
                title: s.title.clone(),
                artist: s.artist.clone(),
            });
        }
        if s.playing != self.playing {
            self.playing = s.playing;
            return Some(if s.playing {
                MediaEvent::PlaybackResumed
            } else {
                MediaEvent::PlaybackPaused
            });
        }
        None
    }
}

/// Choisit la session média à suivre parmi `all`.
///
/// - Application cible : seules ses sessions comptent ; si aucune ne correspond, rien
///   n'est suivi et la détection reste purement audio (spec § 6.1 bis). Parmi elles :
///   la session suivie si elle joue, sinon une qui joue, sinon la session suivie.
/// - Source système : la seule session en lecture ; sinon (pause, plusieurs lectures)
///   la session suivie si elle existe encore.
///
/// Une application peut publier plusieurs sessions sous le même `app_id` (onglets d'un
/// navigateur) : la session suivie (`current`) se reconnaît d'abord à son titre et à
/// son artiste, ce qui évite de basculer de l'une à l'autre à chaque pause.
pub fn select_media_session<'a>(
    all: &'a [MediaSnapshot],
    target_exe: Option<&str>,
    current: Option<&MediaSnapshot>,
) -> Option<&'a MediaSnapshot> {
    let same = |s: &MediaSnapshot, c: &MediaSnapshot| {
        s.app_id == c.app_id && s.title == c.title && s.artist == c.artist
    };
    // La session suivie parmi `pool` : même morceau d'abord, sinon même application.
    let followed = |pool: &[&'a MediaSnapshot]| -> Option<&'a MediaSnapshot> {
        let c = current?;
        pool.iter()
            .copied()
            .find(|s| same(s, c))
            .or_else(|| pool.iter().copied().find(|s| s.app_id == c.app_id))
    };
    let candidates: Vec<&MediaSnapshot> = match target_exe {
        Some(exe) => all
            .iter()
            .filter(|s| media_session_matches(&s.app_id, exe))
            .collect(),
        None => all.iter().collect(),
    };
    let playing: Vec<&MediaSnapshot> = candidates.iter().copied().filter(|s| s.playing).collect();
    if target_exe.is_some() {
        if let Some(&first) = playing.first() {
            let c = current;
            return Some(
                playing
                    .iter()
                    .copied()
                    .find(|s| c.is_some_and(|c| same(s, c)))
                    .unwrap_or(first),
            );
        }
        return followed(&candidates).or_else(|| candidates.first().copied());
    }
    match playing.as_slice() {
        [only] => Some(only),
        [] => followed(&candidates),
        several => followed(several),
    }
}

/// Suit la session média retenue par [`select_media_session`] et en tire les événements.
/// Le suivi repart de zéro quand la session suivie change d'application : le premier
/// instantané de la nouvelle application sert de référence, sans changement de morceau.
pub struct MediaFollower {
    target_exe: Option<String>,
    current: Option<MediaSnapshot>,
    tracker: TrackTracker,
}

impl MediaFollower {
    pub fn new(target_exe: Option<String>) -> Self {
        MediaFollower {
            target_exe,
            current: None,
            tracker: TrackTracker::new(),
        }
    }

    pub fn observe(&mut self, all: &[MediaSnapshot]) -> Option<MediaEvent> {
        let snap = select_media_session(all, self.target_exe.as_deref(), self.current.as_ref())?;
        if self.current.as_ref().map(|c| c.app_id.as_str()) != Some(snap.app_id.as_str()) {
            self.tracker = TrackTracker::new();
        }
        self.current = Some(snap.clone());
        self.tracker.observe(snap)
    }
}

pub fn supports_app_capture(build: u32) -> bool {
    build >= MIN_APP_CAPTURE_BUILD
}

/// Trames de silence à injecter quand une sortie muette n'a rien livré pendant `waited_ms`.
pub fn silence_frames(waited_ms: u32, sample_rate: u32) -> usize {
    (waited_ms as u64 * sample_rate as u64 / 1000) as usize
}

#[derive(Debug, PartialEq, Eq)]
pub enum WatchEvent {
    Unchanged,
    Lost,
    Found(u32),
}

/// Suit la présence d'une application cible entre deux sondages de la table des processus.
pub struct ReattachWatcher {
    exe: String,
    current: Option<u32>,
    initialized: bool,
}

impl ReattachWatcher {
    pub fn new(exe: String) -> Self {
        ReattachWatcher {
            exe,
            current: None,
            initialized: false,
        }
    }

    pub fn poll(&mut self, procs: &[ProcEntry]) -> WatchEvent {
        self.observe(&find_targets(procs, &self.exe))
    }

    /// Comme [`poll`](Self::poll), à partir d'un `find_targets` déjà calculé (sondage
    /// fait dans un autre thread). Le PID suivi est conservé tant qu'il reste candidat.
    pub fn observe(&mut self, candidates: &[u32]) -> WatchEvent {
        let target = match self.current {
            Some(pid) if candidates.contains(&pid) => Some(pid),
            _ => candidates.first().copied(),
        };
        let first = !self.initialized;
        self.initialized = true;
        let event = match (self.current, target) {
            (_, None) if first => WatchEvent::Lost,
            (Some(_), None) => WatchEvent::Lost,
            (None, None) => WatchEvent::Unchanged,
            (Some(a), Some(b)) if a == b => WatchEvent::Unchanged,
            (_, Some(b)) => WatchEvent::Found(b),
        };
        self.current = target;
        event
    }
}
