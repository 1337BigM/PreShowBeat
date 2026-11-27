//! Détection de beats par flux spectral positif sur les basses.
//!
//! Flux = somme, sur les bandes 30–150 Hz, de la hausse (dB) de chaque bande
//! au-dessus de son maximum sur les `LAG` sauts précédents. Les bandes trop
//! loin sous la bande la plus forte du spectre sont ramenées à un plancher
//! relatif, pour ignorer les fuites spectrales d'un contenu sans basses.

use std::collections::VecDeque;

use crate::bands::{BandLayout, N_BANDS};
use crate::spectrum::RawBands;

/// Durée d'historique pour le seuil adaptatif.
const HISTORY_S: f32 = 1.0;
const REFRACTORY_S: f32 = 0.1;
/// Constante de temps de décroissance de l'impulsion (~200 ms jusqu'à ~0,04).
const PULSE_TAU_S: f32 = 0.06;
/// Nombre de sauts précédents dont on prend le maximum comme référence.
const LAG: usize = 3;
/// Nombre maximal de bandes de basses suivies (5 à 48 kHz).
const MAX_BASS_BANDS: usize = 16;
/// Seuil plancher (dB cumulés) au-dessus de médiane + k·MAD.
const FLOOR_DB: f32 = 22.0;
/// Plancher relatif : une bande à plus de 50 dB sous la plus forte est ignorée.
const RELATIVE_FLOOR_DB: f32 = 50.0;
/// En dessous de ce niveau de crête, le saut est considéré muet.
const MIN_LEVEL_DB: f32 = -100.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeatOut {
    pub onset: bool,
    /// 1.0 à l'onset, puis décroissance vers 0.
    pub pulse: f32,
}

pub struct BeatDetector {
    previous: [[f32; MAX_BASS_BANDS]; LAG],
    head: usize,
    filled: usize,
    history: VecDeque<f32>,
    capacity: usize,
    refractory_hops: u32,
    since_onset: u32,
    pulse: f32,
    pulse_decay: f32,
    scratch: Vec<f32>,
}

fn median(sorted: &[f32]) -> f32 {
    let n = sorted.len();
    if n == 0 {
        0.0
    } else if n % 2 == 1 {
        sorted[n / 2]
    } else {
        0.5 * (sorted[n / 2 - 1] + sorted[n / 2])
    }
}

impl BeatDetector {
    pub fn new(hop_secs: f32) -> Self {
        let capacity = (HISTORY_S / hop_secs).round() as usize;
        BeatDetector {
            previous: [[0.0; MAX_BASS_BANDS]; LAG],
            head: 0,
            filled: 0,
            history: VecDeque::with_capacity(capacity),
            capacity,
            refractory_hops: (REFRACTORY_S / hop_secs).ceil() as u32,
            since_onset: u32::MAX,
            pulse: 0.0,
            pulse_decay: (-hop_secs / PULSE_TAU_S).exp(),
            scratch: Vec::with_capacity(capacity),
        }
    }

    /// Saut corrompu : l'impulsion décroît, rien n'est appris.
    pub fn skip(&mut self) -> BeatOut {
        self.since_onset = self.since_onset.saturating_add(1);
        self.pulse *= self.pulse_decay;
        BeatOut {
            onset: false,
            pulse: self.pulse,
        }
    }

    pub fn process(&mut self, raw: &RawBands, layout: &BandLayout, k: f32) -> BeatOut {
        let mut all = [0.0f32; N_BANDS];
        for (l, e) in all.iter_mut().zip(raw.energies.iter()) {
            *l = 10.0 * e.max(1e-15).log10();
        }
        let top = all.iter().copied().fold(f32::MIN, f32::max);
        let range = layout.indices_between(30.0, 150.0);
        let n = range.len().min(MAX_BASS_BANDS);
        let mut levels = [0.0f32; MAX_BASS_BANDS];
        for (dst, &l) in levels.iter_mut().zip(all[range].iter()) {
            *dst = l.max(top - RELATIVE_FLOOR_DB);
        }

        let flux = if self.filled == LAG {
            (0..n)
                .map(|b| {
                    let reference = self.previous.iter().map(|p| p[b]).fold(f32::MIN, f32::max);
                    (levels[b] - reference).max(0.0)
                })
                .sum()
        } else {
            0.0
        };
        // Anneau fixe des LAG derniers sauts : aucune allocation par saut.
        self.previous[self.head] = levels;
        self.head = (self.head + 1) % LAG;
        self.filled = (self.filled + 1).min(LAG);

        self.scratch.clear();
        self.scratch.extend(self.history.iter().copied());
        self.scratch.sort_by(f32::total_cmp);
        let med = median(&self.scratch);
        for v in self.scratch.iter_mut() {
            *v = (*v - med).abs();
        }
        self.scratch.sort_by(f32::total_cmp);
        let mad = median(&self.scratch);

        self.since_onset = self.since_onset.saturating_add(1);
        let onset = top > MIN_LEVEL_DB
            && flux > med + k * mad + FLOOR_DB
            && self.since_onset >= self.refractory_hops;
        if onset {
            self.since_onset = 0;
            self.pulse = 1.0;
        } else {
            self.pulse *= self.pulse_decay;
        }

        self.history.push_back(flux);
        if self.history.len() > self.capacity {
            self.history.pop_front();
        }
        BeatOut {
            onset,
            pulse: self.pulse,
        }
    }
}
