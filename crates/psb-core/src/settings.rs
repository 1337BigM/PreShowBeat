//! Réglages d'analyse exposés à l'utilisateur (curseurs 0–1).

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct AnalysisSettings {
    /// Sensibilité des beats.
    pub sensitivity: f32,
    /// Seuil de drop (plus haut = drops plus rares).
    pub drop_threshold: f32,
    /// Lissage visuel (durée de relâche).
    pub smoothing: f32,
}

impl Default for AnalysisSettings {
    fn default() -> Self {
        AnalysisSettings {
            sensitivity: 0.5,
            drop_threshold: 0.4,
            smoothing: 0.25,
        }
    }
}

fn unit(v: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        fallback
    }
}

impl AnalysisSettings {
    /// Borne chaque curseur à [0, 1] ; une valeur non finie reprend sa valeur par défaut.
    pub fn clamped(self) -> Self {
        let d = Self::default();
        AnalysisSettings {
            sensitivity: unit(self.sensitivity, d.sensitivity),
            drop_threshold: unit(self.drop_threshold, d.drop_threshold),
            smoothing: unit(self.smoothing, d.smoothing),
        }
    }
    /// Coefficient k du seuil médiane + k·MAD des beats.
    pub fn k_beat(&self) -> f32 {
        3.0 - 2.0 * self.sensitivity
    }
    /// Rapport `B_s / B_ref` requis pour un drop.
    pub fn drop_ratio(&self) -> f32 {
        1.1 + 0.9 * self.drop_threshold
    }
    /// Durée de relâche du lissage, en ms.
    pub fn release_ms(&self) -> f32 {
        60.0 + 340.0 * self.smoothing
    }
}

/// Réglages visuels relayés à l'overlay (le cœur ne les interprète pas).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct VisualSettings {
    pub primary_color: String,
    pub secondary_color: String,
    /// Dosage des effets de drop, 0–1.
    pub effect_intensity: f32,
}

impl Default for VisualSettings {
    fn default() -> Self {
        VisualSettings {
            primary_color: "#00E5FF".into(),
            secondary_color: "#FF2BD6".into(),
            effect_intensity: 0.8,
        }
    }
}

/// Source unique de vérité des réglages (spec § 7.3).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Settings {
    pub analysis: AnalysisSettings,
    pub visual: VisualSettings,
}
