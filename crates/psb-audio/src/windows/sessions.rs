//! Énumération des sources : apps ayant une session audio, sur toutes les sorties.

use wasapi::{DeviceEnumerator, Direction, SessionState};

use super::ProcessTable;
use crate::logic::sources_from_sessions;
use crate::types::{AudioError, SourceId, SourceInfo};

fn os(e: impl std::fmt::Display) -> AudioError {
    AudioError::Os(e.to_string())
}

/// Sortie par défaut, puis chaque sortie, puis les applications (dédoublonnées).
pub(crate) fn list_sources(include_apps: bool) -> Result<Vec<SourceInfo>, AudioError> {
    let enumerator = DeviceEnumerator::new().map_err(os)?;
    let mut out = vec![SourceInfo {
        id: SourceId::System { device_id: None },
        label: "Sortie par défaut".into(),
        active: true,
    }];
    let mut sessions: Vec<(u32, bool)> = Vec::new();
    let devices = enumerator
        .get_device_collection(Direction::Render)
        .map_err(os)?;
    for device in &devices {
        let Ok(device) = device else { continue };
        let name = device
            .get_friendlyname()
            .unwrap_or_else(|_| "Sortie".into());
        if let Ok(id) = device.get_id() {
            out.push(SourceInfo {
                id: SourceId::System {
                    device_id: Some(id),
                },
                label: name,
                active: true,
            });
        }
        if !include_apps {
            continue;
        }
        let Ok(manager) = device.get_iaudiosessionmanager() else {
            continue;
        };
        let Ok(list) = manager.get_audiosessionenumerator() else {
            continue;
        };
        for i in 0..list.get_count().unwrap_or(0) {
            let Ok(session) = list.get_session(i) else {
                continue;
            };
            let Ok(pid) = session.get_process_id() else {
                continue;
            };
            let active = matches!(session.get_state(), Ok(SessionState::Active));
            sessions.push((pid, active));
        }
    }
    if include_apps {
        let procs = ProcessTable::new().snapshot();
        out.extend(sources_from_sessions(&sessions, &procs));
    }
    Ok(out)
}
