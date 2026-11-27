//! Normalisation adaptative (AGC), lissage et agrégats.

use crate::bands::{BandLayout, N_BANDS};
use crate::settings::AnalysisSettings;
use crate::spectrum::RawBands;

/// Plage dynamique affichée sous la référence, en dB.
const RANGE_DB: f32 = 60.0;
/// Plage de l'énergie globale sous sa référence, en dB.
const ENERGY_RANGE_DB: f32 = 30.0;
/// Décroissance de la référence : 60 dB en 10 s.
const REF_DECAY_DB_PER_S: f32 = 6.0;
/// Compensation de pente spectrale (dB par octave au-dessus de 100 Hz).
const TILT_DB_PER_OCTAVE: f32 = 3.0;
const ATTACK_MS: f32 = 10.0;
const ENERGY_TAU_MS: f32 = 300.0;
const FLOOR_DB: f32 = -120.0;

/// Sortie de l'AGC pour un saut.
#[derive(Clone, Debug, PartialEq)]
pub struct AgcOut {
    pub bands: [u8; N_BANDS],
    pub bass: f32,
    pub mid: f32,
    pub high: f32,
    pub energy: f32,
}

pub struct Agc {
    hop_secs: f32,
    attack: f32,
    release: f32,
    energy_coef: f32,
    reference_db: f32,
    energy_ref_db: f32,
    mean_sq: f32,
    smoothed: [f32; N_BANDS],
}

fn coef(hop_secs: f32, tau_ms: f32) -> f32 {
    1.0 - (-hop_secs * 1000.0 / tau_ms).exp()
}

fn db(power: f32) -> f32 {
    (10.0 * (power.max(1e-12)).log10()).max(FLOOR_DB)
}

impl Agc {
    pub fn new(hop_secs: f32, settings: &AnalysisSettings) -> Self {
        Agc {
            hop_secs,
            attack: coef(hop_secs, ATTACK_MS),
            release: coef(hop_secs, settings.release_ms()),
            energy_coef: coef(hop_secs, ENERGY_TAU_MS),
            reference_db: FLOOR_DB,
            energy_ref_db: FLOOR_DB,
            mean_sq: 0.0,
            smoothed: [0.0; N_BANDS],
        }
    }

    pub fn set_settings(&mut self, settings: &AnalysisSettings) {
        self.release = coef(self.hop_secs, settings.release_ms());
    }

    /// Sortie courante sans rien apprendre (saut corrompu).
    pub fn hold(&self, layout: &BandLayout) -> AgcOut {
        let mut bands = [0u8; N_BANDS];
        for (b, s) in bands.iter_mut().zip(self.smoothed.iter()) {
            *b = (*s * 255.0).round() as u8;
        }
        let e_db = db(self.mean_sq);
        let energy =
            ((e_db - (self.energy_ref_db - ENERGY_RANGE_DB)) / ENERGY_RANGE_DB).clamp(0.0, 1.0);
        self.aggregate(bands, energy, layout)
    }

    fn aggregate(&self, bands: [u8; N_BANDS], energy: f32, layout: &BandLayout) -> AgcOut {
        let mean = |r: std::ops::Range<usize>| {
            if r.is_empty() {
                0.0
            } else {
                self.smoothed[r.clone()].iter().sum::<f32>() / r.len() as f32
            }
        };
        AgcOut {
            bands,
            bass: mean(layout.indices_between(30.0, 150.0)),
            mid: mean(layout.indices_between(150.0, 2000.0)),
            high: mean(layout.indices_between(2000.0, 16_000.0)),
            energy,
        }
    }

    pub fn process(&mut self, raw: &RawBands, layout: &BandLayout, silent: bool) -> AgcOut {
        // Spectre compensé en pente, référence globale = maximum glissant.
        let mut levels = [FLOOR_DB; N_BANDS];
        for (i, l) in levels.iter_mut().enumerate() {
            let tilt = TILT_DB_PER_OCTAVE * (layout.centers_hz[i] / 100.0).log2();
            *l = db(raw.energies[i]) + tilt;
        }
        let peak = levels.iter().copied().fold(FLOOR_DB, f32::max);
        if !silent {
            self.reference_db = (self.reference_db - REF_DECAY_DB_PER_S * self.hop_secs).max(peak);
        }
        let floor = self.reference_db - RANGE_DB;
        let mut bands = [0u8; N_BANDS];
        for i in 0..N_BANDS {
            // En silence, rien à afficher : les barres retombent (sinon le plancher de
            // bruit, normalisé contre une référence jamais établie, s'afficherait plein).
            let target = if silent {
                0.0
            } else {
                ((levels[i] - floor) / RANGE_DB).clamp(0.0, 1.0)
            };
            let s = &mut self.smoothed[i];
            let c = if target > *s {
                self.attack
            } else {
                self.release
            };
            *s += c * (target - *s);
            bands[i] = (*s * 255.0).round() as u8;
        }

        self.mean_sq += self.energy_coef * (raw.rms * raw.rms - self.mean_sq);
        let e_db = db(self.mean_sq);
        if !silent {
            self.energy_ref_db =
                (self.energy_ref_db - REF_DECAY_DB_PER_S * self.hop_secs).max(e_db);
        }
        let energy = if silent {
            0.0
        } else {
            ((e_db - (self.energy_ref_db - ENERGY_RANGE_DB)) / ENERGY_RANGE_DB).clamp(0.0, 1.0)
        };

        self.aggregate(bands, energy, layout)
    }
}
