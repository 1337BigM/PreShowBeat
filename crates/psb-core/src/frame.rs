//! Trames d'analyse émises par le cœur (spec § 6.4).

use serde::{Serialize, Serializer};

use crate::bands::N_BANDS;

/// État du détecteur de drop.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DetectorState {
    WarmUp,
    Normal,
    Breakdown,
    Cooldown,
    Silence,
}

/// Déclenchement d'un drop.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct DropEvent {
    pub t_ms: u64,
    /// Ampleur du saut, 0–1.
    pub intensity: f32,
}

/// Résultat d'un saut d'analyse.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct AnalysisFrame {
    /// Temps depuis le début de la capture, dérivé du compteur d'échantillons.
    pub t_ms: u64,
    #[serde(serialize_with = "as_slice")]
    pub bands: [u8; N_BANDS],
    pub bass: f32,
    pub mid: f32,
    pub high: f32,
    pub energy: f32,
    /// Impulsion de beat, 0–1.
    pub beat: f32,
    /// Présent uniquement sur la trame du déclenchement.
    pub drop: Option<DropEvent>,
    pub state: DetectorState,
}

fn as_slice<S: Serializer>(bands: &[u8; N_BANDS], s: S) -> Result<S::Ok, S::Error> {
    bands.as_slice().serialize(s)
}
