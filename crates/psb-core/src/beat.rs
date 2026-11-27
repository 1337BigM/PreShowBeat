//! Détection de beats par flux spectral positif sur les basses.
//!
//! Flux = somme, sur les bandes 30–150 Hz, de la hausse (dB) de chaque bande
//! au-dessus de son maximum sur les `LAG` sauts précédents. Les bandes trop
//! loin sous la bande la plus forte du spectre sont ramenées à un plancher
//! relatif, pour ignorer les fuites spectrales d'un contenu sans basses. Le flux
//! est cumulé sur `FLUX_WINDOW` sauts (balayage descendant d'un kick), et le seuil
//! plancher suit le curseur « Sensibilité ».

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
/// Nombre de sauts dont le flux est cumulé (~43 ms à 48 kHz). La hauteur d'un kick
/// descend : sa montée balaye les bandes des aigus vers les graves en 4–5 sauts, et le flux
/// d'un saut isolé n'en voit qu'un morceau (calage J4 sur « Loop », « Take Me », « 3am »).
const FLUX_WINDOW: usize = 4;
/// Seuil plancher (dB cumulés) au-dessus de médiane + k·MAD du flux cumulé, selon la
/// sensibilité : `FLOOR_STRICT_DB` à sensibilité 0 (k = 3), `FLOOR_LOOSE_DB` à 1 (k = 1).
/// À 0,5 (27 dB), le bruit blanc ne déclenche rien (excès maximal mesuré : 26 dB) et les
/// kicks réels passent (excès de 25 à 41 dB).
const FLOOR_STRICT_DB: f32 = 40.0;
const FLOOR_LOOSE_DB: f32 = 14.0;

fn floor_db(k: f32) -> f32 {
    let strictness = ((k - 1.0) / 2.0).clamp(0.0, 1.0);
    FLOOR_LOOSE_DB + (FLOOR_STRICT_DB - FLOOR_LOOSE_DB) * strictness
}
/// Plancher relatif : une bande à plus de 50 dB sous la plus forte est ignorée.
const RELATIVE_FLOOR_DB: f32 = 50.0;
/// En dessous de ce niveau de crête, le saut est considéré muet.
const MIN_LEVEL_DB: f32 = -100.0;
/// k du beat de référence (sensibilité 0,5) : celui que les drops de référence valident.
const K_REF: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeatOut {
    /// Beat affiché, réglé par le curseur « Sensibilité ».
    pub onset: bool,
    /// 1.0 à l'onset, puis décroissance vers 0.
    pub pulse: f32,
    /// Beat de référence, indépendant de la sensibilité : seul utilisé pour confirmer un
    /// drop (sinon monter la sensibilité ferait naître de faux drops).
    pub onset_ref: bool,
    pub pulse_ref: f32,
}

pub struct BeatDetector {
    previous: [[f32; MAX_BASS_BANDS]; LAG],
    head: usize,
    window: [f32; FLUX_WINDOW],
    window_head: usize,
    filled: usize,
    history: VecDeque<f32>,
    capacity: usize,
    refractory_hops: u32,
    since_onset: u32,
    pulse: f32,
    since_ref: u32,
    pulse_ref: f32,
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
            window: [0.0; FLUX_WINDOW],
            window_head: 0,
            filled: 0,
            history: VecDeque::with_capacity(capacity),
            capacity,
            refractory_hops: (REFRACTORY_S / hop_secs).ceil() as u32,
            since_onset: u32::MAX,
            pulse: 0.0,
            since_ref: u32::MAX,
            pulse_ref: 0.0,
            pulse_decay: (-hop_secs / PULSE_TAU_S).exp(),
            scratch: Vec::with_capacity(capacity),
        }
    }

    /// Saut corrompu : l'impulsion décroît, rien n'est appris.
    pub fn skip(&mut self) -> BeatOut {
        self.since_onset = self.since_onset.saturating_add(1);
        self.since_ref = self.since_ref.saturating_add(1);
        self.pulse *= self.pulse_decay;
        self.pulse_ref *= self.pulse_decay;
        BeatOut {
            onset: false,
            pulse: self.pulse,
            onset_ref: false,
            pulse_ref: self.pulse_ref,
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

        let hop_flux: f32 = if self.filled == LAG {
            (0..n)
                .map(|b| {
                    let reference = self.previous.iter().map(|p| p[b]).fold(f32::MIN, f32::max);
                    (levels[b] - reference).max(0.0)
                })
                .sum()
        } else {
            0.0
        };
        // Flux cumulé sur les FLUX_WINDOW derniers sauts (anneau fixe).
        self.window[self.window_head] = hop_flux;
        self.window_head = (self.window_head + 1) % FLUX_WINDOW;
        let flux: f32 = self.window.iter().sum();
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

        let audible = top > MIN_LEVEL_DB;
        let onset = self.step(audible && flux > med + k * mad + floor_db(k), false);
        let onset_ref = self.step(audible && flux > med + K_REF * mad + floor_db(K_REF), true);

        self.history.push_back(flux);
        if self.history.len() > self.capacity {
            self.history.pop_front();
        }
        BeatOut {
            onset,
            pulse: self.pulse,
            onset_ref,
            pulse_ref: self.pulse_ref,
        }
    }

    /// Période réfractaire et impulsion d'un des deux beats (affiché ou de référence).
    fn step(&mut self, above: bool, reference: bool) -> bool {
        let (since, pulse) = if reference {
            (&mut self.since_ref, &mut self.pulse_ref)
        } else {
            (&mut self.since_onset, &mut self.pulse)
        };
        *since = since.saturating_add(1);
        let onset = above && *since >= self.refractory_hops;
        if onset {
            *since = 0;
            *pulse = 1.0;
        } else {
            *pulse *= self.pulse_decay;
        }
        onset
    }
}
