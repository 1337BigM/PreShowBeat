//! Détecteur de drop : machine à états explicite (spec § 6.3).

use std::collections::VecDeque;

use crate::bands::BandLayout;
use crate::beat::BeatOut;
use crate::frame::{DetectorState, DropEvent};
use crate::spectrum::RawBands;

/// Bande des basses suivie par le détecteur (spec § 6.2).
const SUB_LO_HZ: f32 = 30.0;
const SUB_HI_HZ: f32 = 150.0;
const TAU_B_S: f32 = 0.25;
const TAU_B_M: f32 = 2.0;
const TAU_E_S: f32 = 0.5;
const TAU_E_L: f32 = 8.0;
/// Fenêtre du percentile de référence des basses.
const B_REF_WINDOW_S: f32 = 30.0;
const B_REF_PERCENTILE: f32 = 0.75;
/// `B_ref` est échantillonné et recalculé tous les N sauts.
const B_REF_EVERY_HOPS: u32 = 10;
const BREAKDOWN_FRACTION: f32 = 0.45;
/// Pendant l'armement, l'énergie courte doit rester à moins de 10 dB de l'énergie longue.
const BREAKDOWN_MIN_ENERGY: f32 = 0.1;
/// Durée maximale d'effondrement d'énergie tolérée pendant un Breakdown.
const BREAKDOWN_MAX_GAP_S: f32 = 1.0;
const BREAKDOWN_MIN_S: f32 = 2.0;
const BREAKDOWN_TIMEOUT_S: f32 = 30.0;
const ENERGY_RATIO: f32 = 1.4;
const COOLDOWN_S: f32 = 12.0;
const WARMUP_S: f32 = 5.0;
/// −60 dBFS.
const SILENCE_RMS: f32 = 1e-3;
const SILENCE_MIN_S: f32 = 1.0;
/// Part minimale des basses dans le spectre pour qu'un morceau puisse « perdre » ses basses.
const MIN_BASS_SHARE: f32 = 0.1;
/// Impulsion de beat considérée comme un beat récent.
const RECENT_BEAT_PULSE: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropOut {
    pub state: DetectorState,
    pub drop: Option<DropEvent>,
}

pub struct DropDetector {
    hop_secs: f32,
    state: DetectorState,
    /// Sauts passés dans l'état courant (en Normal : sauts consécutifs en condition de Breakdown).
    counter: u32,
    silent_hops: u32,
    /// Sauts consécutifs d'énergie effondrée pendant un Breakdown.
    gap_hops: u32,
    silent_now: bool,
    /// Après un abandon de Breakdown : pas de réarmement avant le retour des basses.
    rearm_blocked: bool,
    /// Sauts intégrés aux moyennes depuis la dernière remise à zéro.
    samples: u32,
    b_s: f32,
    b_m: f32,
    e_s: f32,
    e_l: f32,
    /// Part lissée des basses dans le spectre.
    share: f32,
    b_ref: f32,
    ring: VecDeque<f32>,
    ring_capacity: usize,
    since_sample: u32,
    scratch: Vec<f32>,
}

fn coef(hop_secs: f32, tau_s: f32) -> f32 {
    1.0 - (-hop_secs / tau_s).exp()
}

impl DropDetector {
    pub fn new(hop_secs: f32) -> Self {
        let ring_capacity =
            (B_REF_WINDOW_S / (hop_secs * B_REF_EVERY_HOPS as f32)).round() as usize;
        DropDetector {
            hop_secs,
            state: DetectorState::WarmUp,
            counter: 0,
            silent_hops: 0,
            gap_hops: 0,
            silent_now: false,
            rearm_blocked: false,
            samples: 0,
            b_s: 0.0,
            b_m: 0.0,
            e_s: 0.0,
            e_l: 0.0,
            share: 0.0,
            b_ref: 0.0,
            ring: VecDeque::with_capacity(ring_capacity),
            ring_capacity,
            since_sample: 0,
            scratch: Vec::with_capacity(ring_capacity),
        }
    }

    fn hops(&self, secs: f32) -> u32 {
        (secs / self.hop_secs).round() as u32
    }

    fn reset_history(&mut self) {
        self.samples = 0;
        self.b_s = 0.0;
        self.b_m = 0.0;
        self.e_s = 0.0;
        self.e_l = 0.0;
        self.share = 0.0;
        self.b_ref = 0.0;
        self.ring.clear();
        self.since_sample = 0;
        self.rearm_blocked = false;
    }

    fn enter(&mut self, state: DetectorState) {
        self.state = state;
        self.counter = 0;
        self.gap_hops = 0;
    }

    /// Changement de morceau signalé par le lecteur : retour en WarmUp, historiques remis à zéro.
    pub fn on_track_changed(&mut self) {
        self.reset_history();
        self.enter(DetectorState::WarmUp);
    }

    /// Rapport E_s / E_l (diagnostic) ; 1.0 tant que E_l est nul.
    pub fn energy_ratio(&self) -> f32 {
        if self.e_l > 0.0 {
            self.e_s / self.e_l
        } else {
            1.0
        }
    }

    /// État courant.
    pub fn state(&self) -> DetectorState {
        self.state
    }

    /// Vrai si le saut courant est sous le seuil de silence.
    pub fn is_silent(&self) -> bool {
        self.silent_now
    }

    pub fn process(
        &mut self,
        t_ms: u64,
        raw: &RawBands,
        layout: &BandLayout,
        beat: &BeatOut,
        ratio: f32,
    ) -> DropOut {
        self.silent_now = raw.rms < SILENCE_RMS;
        if self.silent_now {
            self.silent_hops = self.silent_hops.saturating_add(1);
            if self.silent_hops > self.hops(SILENCE_MIN_S) && self.state != DetectorState::Silence {
                self.enter(DetectorState::Silence);
            }
            // Historiques gelés pendant le silence.
            return DropOut {
                state: self.state,
                drop: None,
            };
        }
        self.silent_hops = 0;
        if self.state == DetectorState::Silence {
            self.enter(DetectorState::WarmUp);
        }

        self.update_history(raw, layout);

        let mut drop = None;
        self.counter = self.counter.saturating_add(1);
        match self.state {
            DetectorState::WarmUp => {
                if self.counter >= self.hops(WARMUP_S) {
                    self.enter(DetectorState::Normal);
                }
            }
            DetectorState::Normal => {
                let low = self.b_m < BREAKDOWN_FRACTION * self.b_ref;
                if !low {
                    self.rearm_blocked = false;
                }
                // Un breakdown musical garde de l'énergie ; une pause quasi muette n'en est pas un.
                let sounding = self.e_s >= BREAKDOWN_MIN_ENERGY * self.e_l;
                if low && sounding && !self.rearm_blocked && self.share >= MIN_BASS_SHARE {
                    if self.counter >= self.hops(BREAKDOWN_MIN_S) {
                        self.enter(DetectorState::Breakdown);
                    }
                } else {
                    self.counter = 0;
                }
            }
            DetectorState::Breakdown => {
                let bass_back = self.b_s > ratio * self.b_ref;
                let energy_up = self.e_s > ENERGY_RATIO * self.e_l;
                let beat_now = beat.onset || beat.pulse >= RECENT_BEAT_PULSE;
                if bass_back && energy_up && beat_now {
                    let x = self.b_s / (ratio * self.b_ref);
                    let y = self.e_s / (ENERGY_RATIO * self.e_l);
                    let intensity = (1.0 - 1.0 / (x * y)).clamp(0.0, 1.0);
                    drop = Some(DropEvent { t_ms, intensity });
                    self.enter(DetectorState::Cooldown);
                } else if self.counter >= self.hops(BREAKDOWN_TIMEOUT_S) {
                    self.rearm_blocked = true;
                    self.enter(DetectorState::Normal);
                } else {
                    // Un trou de plus d'une seconde (pause de parole) désarme ;
                    // un silence d'une mesure avant le drop reste toléré.
                    if self.e_s < BREAKDOWN_MIN_ENERGY * self.e_l {
                        self.gap_hops += 1;
                    } else {
                        self.gap_hops = 0;
                    }
                    if self.gap_hops > self.hops(BREAKDOWN_MAX_GAP_S) {
                        self.enter(DetectorState::Normal);
                    }
                }
            }
            DetectorState::Cooldown => {
                if self.counter >= self.hops(COOLDOWN_S) {
                    self.enter(DetectorState::Normal);
                }
            }
            DetectorState::Silence => {}
        }
        DropOut {
            state: self.state,
            drop,
        }
    }

    fn update_history(&mut self, raw: &RawBands, layout: &BandLayout) {
        let bass: f32 = raw.energies[layout.indices_between(SUB_LO_HZ, SUB_HI_HZ)]
            .iter()
            .sum();
        let total: f32 = raw.energies.iter().sum();
        let power = raw.rms * raw.rms;
        let h = self.hop_secs;
        let share = if total > 0.0 { bass / total } else { 0.0 };
        // Moyennes exponentielles corrigées du biais de démarrage : tant que l'historique
        // est plus court que τ, c'est la moyenne cumulée (sinon E_l part de 0 et la
        // garde E_s/E_l est acquise d'office en début de morceau).
        self.samples = self.samples.saturating_add(1);
        let warm = 1.0 / self.samples as f32;
        let c = |tau: f32| coef(h, tau).max(warm);
        self.b_s += c(TAU_B_S) * (bass - self.b_s);
        self.b_m += c(TAU_B_M) * (bass - self.b_m);
        self.e_s += c(TAU_E_S) * (power - self.e_s);
        self.e_l += c(TAU_E_L) * (power - self.e_l);
        self.share += c(TAU_E_L) * (share - self.share);

        self.since_sample += 1;
        if self.since_sample >= B_REF_EVERY_HOPS || self.ring.is_empty() {
            self.since_sample = 0;
            self.ring.push_back(self.b_s);
            if self.ring.len() > self.ring_capacity {
                self.ring.pop_front();
            }
            self.scratch.clear();
            self.scratch.extend(self.ring.iter().copied());
            self.scratch.sort_by(f32::total_cmp);
            let idx = ((self.scratch.len() - 1) as f32 * B_REF_PERCENTILE).round() as usize;
            self.b_ref = self.scratch[idx];
        }
    }
}
