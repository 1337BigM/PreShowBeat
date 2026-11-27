//! Implémentation Windows : WASAPI (capture) et sessions média système.

mod capture;
mod media;
mod sessions;

pub use capture::WasapiBackend;
pub use media::SystemMediaEvents;

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};

use crate::logic::ProcEntry;

/// Numéro de build Windows (0 si illisible).
pub fn windows_build() -> u32 {
    System::kernel_version()
        .ok()
        .and_then(|v| {
            v.split(|c: char| !c.is_ascii_digit())
                .filter(|s| !s.is_empty())
                .map(|s| s.parse::<u32>().unwrap_or(0))
                .find(|&n| n >= 10_000)
        })
        .unwrap_or(0)
}

/// Table des processus (PID, parent, exécutable) pour la logique pure.
pub(crate) struct ProcessTable {
    sys: Option<System>,
}

impl ProcessTable {
    pub(crate) fn new() -> Self {
        ProcessTable {
            sys: System::new_with_specifics(RefreshKind::nothing()).ok(),
        }
    }

    pub(crate) fn snapshot(&mut self) -> Vec<ProcEntry> {
        let Some(sys) = self.sys.as_mut() else {
            return Vec::new();
        };
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing(),
        );
        sys.processes()
            .iter()
            .map(|(pid, p)| ProcEntry {
                pid: pid.as_u32(),
                parent: p.parent().map(|pp| pp.as_u32()),
                exe: p.name().to_string_lossy().into_owned(),
            })
            .collect()
    }
}

/// Initialise COM (MTA) pour le thread courant ; sans effet s'il l'est déjà.
pub(crate) fn init_com() {
    let _ = wasapi::initialize_mta();
}

/// Priorité temps réel « Pro Audio » (MMCSS) pour le thread courant ; échec ignoré.
pub(crate) fn boost_thread() {
    use windows::Win32::System::Threading::AvSetMmThreadCharacteristicsW;
    use windows::core::w;
    let mut index = 0u32;
    // SAFETY : appel système sans pointeur conservé ; le HANDLE renvoyé reste valide
    // pour la durée du thread, ce qui est l'usage voulu.
    let _ = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut index) };
}
