//! Protocole JSON v1 entre le serveur et l'overlay (spec § 7.2).

use psb_core::{AnalysisFrame, DetectorState, Settings};

use crate::countdown::CountdownView;
use serde::{Deserialize, Serialize, Serializer};

pub const PROTOCOL_VERSION: u32 = 1;

fn round3<S: Serializer>(v: &f32, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_f32((v * 1000.0).round() / 1000.0)
}

/// Trame décimée envoyée à 60 Hz.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct FrameMsg {
    pub t: u64,
    pub b: Vec<u8>,
    #[serde(serialize_with = "round3")]
    pub bass: f32,
    #[serde(serialize_with = "round3")]
    pub mid: f32,
    #[serde(serialize_with = "round3")]
    pub high: f32,
    #[serde(serialize_with = "round3")]
    pub energy: f32,
    #[serde(serialize_with = "round3")]
    pub beat: f32,
    pub state: DetectorState,
}

impl From<&AnalysisFrame> for FrameMsg {
    fn from(f: &AnalysisFrame) -> Self {
        FrameMsg {
            t: f.t_ms,
            b: f.bands.to_vec(),
            bass: f.bass,
            mid: f.mid,
            high: f.high,
            energy: f.energy,
            beat: f.beat,
            state: f.state,
        }
    }
}

/// État de la capture vu par l'app et les clients.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CaptureState {
    Stopped,
    Starting,
    Running,
    /// Source absente ou perdue : ré-attache automatique à son retour.
    Lost,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Status {
    /// `capture == Running` (champ historique du protocole v1).
    pub capturing: bool,
    pub capture: CaptureState,
    pub source: Option<String>,
    /// Nombre de clients `overlay` connectés (OBS).
    pub clients: usize,
}

#[derive(Serialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ServerMsg {
    Hello {
        v: u32,
        settings: Settings,
        status: Status,
        /// Ajout J4 : état du compte à rebours pour un client arrivé en cours de route.
        countdown: CountdownView,
    },
    Frame(FrameMsg),
    Drop {
        t: u64,
        intensity: f32,
    },
    Settings {
        settings: Settings,
    },
    Status(Status),
    /// Ajout J4.
    Countdown(CountdownView),
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Overlay,
    Preview,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ClientMsg {
    Hello { role: Role },
}
