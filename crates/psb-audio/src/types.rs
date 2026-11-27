//! Types et traits de capture et de sessions média (indépendants de l'OS).

use serde::{Deserialize, Serialize};

/// Source audio à capter, désignée par nom d'exécutable (jamais par PID).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SourceId {
    App {
        exe: String,
    },
    /// Sortie de rendu ; `None` = sortie par défaut.
    System {
        device_id: Option<String>,
    },
}

impl SourceId {
    /// `"system"`, `"system:<id>"`, sinon un nom d'exécutable.
    pub fn parse(s: &str) -> SourceId {
        let s = s.trim();
        if s.eq_ignore_ascii_case("system") {
            SourceId::System { device_id: None }
        } else if let Some(id) = s.strip_prefix("system:") {
            SourceId::System {
                device_id: Some(id.to_string()),
            }
        } else {
            SourceId::App { exe: s.to_string() }
        }
    }

    /// Forme texte, inverse de [`SourceId::parse`] (`exe`, `system`, `system:<id>`).
    pub fn to_arg(&self) -> String {
        match self {
            SourceId::App { exe } => exe.clone(),
            SourceId::System { device_id: None } => "system".to_string(),
            SourceId::System {
                device_id: Some(id),
            } => format!("system:{id}"),
        }
    }

    /// Libellé lisible par défaut.
    pub fn label_hint(&self) -> String {
        match self {
            SourceId::App { exe } => exe_stem(exe).to_string(),
            SourceId::System { device_id: None } => "Sortie par défaut".to_string(),
            SourceId::System {
                device_id: Some(id),
            } => format!("Sortie {id}"),
        }
    }
}

/// Nom d'exécutable sans l'extension `.exe` (insensible à la casse).
pub fn exe_stem(exe: &str) -> &str {
    match exe.len().checked_sub(4) {
        Some(i) if exe.is_char_boundary(i) && exe[i..].eq_ignore_ascii_case(".exe") => &exe[..i],
        _ => exe,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceInfo {
    pub id: SourceId,
    pub label: String,
    /// Vrai si la source joue du son en ce moment.
    pub active: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaptureFormat {
    pub sample_rate: u32,
    pub channels: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureStatus {
    Running,
    /// La source (application cible ou sortie) n'existe pas ou plus ; ré-attache
    /// automatique à son retour.
    SourceLost,
    /// Capture reprise après une perte, ou rouverte sur la nouvelle sortie par défaut.
    Reattached,
}

/// Reçoit les échantillons capturés (thread de capture).
pub trait AudioSink: Send + 'static {
    fn on_samples(&mut self, interleaved: &[f32]);
    fn on_status(&mut self, status: CaptureStatus);
    /// Le système signale un trou dans le flux capturé (paquets perdus). Ne doit pas bloquer.
    fn on_discontinuity(&mut self) {}
}

pub trait AudioBackend: Send {
    fn list_sources(&self) -> Result<Vec<SourceInfo>, AudioError>;
    /// Faux sous Windows < build 20348 : seule la capture d'une sortie est possible.
    fn supports_app_capture(&self) -> bool;
    fn start(
        &mut self,
        source: &SourceId,
        sink: Box<dyn AudioSink>,
    ) -> Result<CaptureFormat, AudioError>;
    fn stop(&mut self);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MediaEvent {
    TrackChanged {
        app_id: String,
        title: String,
        artist: String,
    },
    PlaybackPaused,
    PlaybackResumed,
}

pub trait MediaEvents: Send {
    /// `target_exe` : ne suivre que la session de cette application (sinon la seule qui joue).
    fn subscribe(
        &mut self,
        target_exe: Option<String>,
        sink: Box<dyn FnMut(MediaEvent) + Send>,
    ) -> Result<(), AudioError>;
    fn unsubscribe(&mut self);
}

#[derive(thiserror::Error, Debug)]
pub enum AudioError {
    #[error("source introuvable : {0}")]
    SourceNotFound(String),
    #[error("capture par application non prise en charge (Windows < build 20348)")]
    AppCaptureUnsupported,
    #[error("erreur système : {0}")]
    Os(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_source_ids() {
        assert_eq!(
            SourceId::parse("Metrolist.exe"),
            SourceId::App {
                exe: "Metrolist.exe".into()
            }
        );
        assert_eq!(
            SourceId::parse("system"),
            SourceId::System { device_id: None }
        );
        assert_eq!(
            SourceId::parse("system:{0.0.0.00000000}.{abc}"),
            SourceId::System {
                device_id: Some("{0.0.0.00000000}.{abc}".into())
            }
        );
    }

    #[test]
    fn source_id_roundtrips_in_json() {
        for id in [
            SourceId::App {
                exe: "Spotify.exe".into(),
            },
            SourceId::System { device_id: None },
            SourceId::System {
                device_id: Some("x".into()),
            },
        ] {
            let json = serde_json::to_string(&id).unwrap();
            assert_eq!(serde_json::from_str::<SourceId>(&json).unwrap(), id);
        }
    }

    #[test]
    fn to_arg_roundtrips_with_parse() {
        for id in [
            SourceId::App {
                exe: "Metrolist.exe".into(),
            },
            SourceId::System { device_id: None },
            SourceId::System {
                device_id: Some("{0.0.0.00000000}.{abc}".into()),
            },
        ] {
            assert_eq!(SourceId::parse(&id.to_arg()), id);
        }
        assert_eq!(SourceId::System { device_id: None }.to_arg(), "system");
    }

    #[test]
    fn label_hint_is_readable() {
        assert_eq!(SourceId::parse("Metrolist.exe").label_hint(), "Metrolist");
        assert_eq!(SourceId::parse("system").label_hint(), "Sortie par défaut");
    }
}
