//! Réglages d'analyse exposés à l'utilisateur (curseurs 0–1).

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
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
#[serde(default)]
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

/// Source unique de vérité des réglages (spec § 7.3). Un champ manquant prend sa valeur
/// par défaut, un champ inconnu est ignoré (fichier d'une autre version).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Settings {
    pub analysis: AnalysisSettings,
    pub visual: VisualSettings,
}

/// Couleur `#RRGGBB` (hexadécimal, casse indifférente).
pub fn is_hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

impl Settings {
    /// Curseurs bornés ; une couleur invalide ou une intensité non finie reprend sa valeur
    /// par défaut.
    pub fn validated(self) -> Settings {
        let d = VisualSettings::default();
        let color = |c: String, fallback: String| if is_hex_color(&c) { c } else { fallback };
        Settings {
            analysis: self.analysis.clamped(),
            visual: VisualSettings {
                primary_color: color(self.visual.primary_color, d.primary_color),
                secondary_color: color(self.visual.secondary_color, d.secondary_color),
                effect_intensity: unit(self.visual.effect_intensity, d.effect_intensity),
            },
        }
    }

    /// Applique les seuls champs fournis ; une couleur invalide garde la valeur précédente.
    pub fn apply(&self, patch: &SettingsPatch) -> Settings {
        let mut out = self.clone();
        if let Some(a) = &patch.analysis {
            let s = &mut out.analysis;
            s.sensitivity = a.sensitivity.unwrap_or(s.sensitivity);
            s.drop_threshold = a.drop_threshold.unwrap_or(s.drop_threshold);
            s.smoothing = a.smoothing.unwrap_or(s.smoothing);
        }
        if let Some(v) = &patch.visual {
            let s = &mut out.visual;
            for (field, value) in [
                (&mut s.primary_color, &v.primary_color),
                (&mut s.secondary_color, &v.secondary_color),
            ] {
                if let Some(c) = value.as_ref().filter(|c| is_hex_color(c)) {
                    field.clone_from(c);
                }
            }
            s.effect_intensity = v.effect_intensity.unwrap_or(s.effect_intensity);
        }
        out.validated()
    }
}

/// Modification partielle envoyée par l'UI : seuls les champs présents changent.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct SettingsPatch {
    pub analysis: Option<AnalysisPatch>,
    pub visual: Option<VisualPatch>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct AnalysisPatch {
    pub sensitivity: Option<f32>,
    pub drop_threshold: Option<f32>,
    pub smoothing: Option<f32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct VisualPatch {
    pub primary_color: Option<String>,
    pub secondary_color: Option<String>,
    pub effect_intensity: Option<f32>,
}
