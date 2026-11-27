//! Détecteur de drop : machine à états explicite (spec § 6.3).
//!
//! Constantes calées sur les traces réelles de l'auteur et les fixtures CC0
//! (note `docs/notes/2026-11-27-j2b-calage.md`).

use std::collections::VecDeque;

use crate::bands::BandLayout;
use crate::beat::BeatOut;
use crate::frame::{DetectorState, DropEvent};
use crate::spectrum::RawBands;

/// Bande des basses suivie par le détecteur (spec § 6.2).
const SUB_LO_HZ: f32 = 30.0;
const SUB_HI_HZ: f32 = 150.0;
const TAU_B_S: f32 = 0.25;
/// Moyen terme réactif : beaucoup de drops ne sont précédés que de 1,5 à 3 s sans basses.
const TAU_B_M: f32 = 1.0;
const TAU_E_S: f32 = 0.5;
const TAU_E_L: f32 = 8.0;
/// Lissage de la part des basses vérifiée au déclenchement.
const TAU_SHARE: f32 = 0.5;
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
const BREAKDOWN_MIN_S: f32 = 1.0;
const BREAKDOWN_TIMEOUT_S: f32 = 30.0;
const ENERGY_RATIO: f32 = 1.4;
/// Le retour doit tenir cette durée avant d'être émis (daté de son début).
const CONFIRM_S: f32 = 0.3;
/// Retour franc (basses à plus de `FAST_BASS` fois le seuil) : confirmé dès `FAST_CONFIRM_S`,
/// pour que l'effet tombe sur le drop. Calage J4 : vrais drops de 4,4 à 1 162 fois le seuil
/// après 0,1 s (3am, Loop, Ascend, Flying Temple), faux retours au plus 1,33.
const FAST_CONFIRM_S: f32 = 0.1;
const FAST_BASS: f32 = 2.5;
/// Pendant la confirmation, les basses peuvent pulser (kicks) mais pas retomber sous
/// cette fraction de `B_ref` : une montée rythmée par des kicks seuls retombe entre
/// les coups, un vrai drop apporte des basses soutenues.
const SUSTAIN_FRACTION: f32 = 0.85;
/// Un beat dans cette fenêtre avant le retour, ou pendant la confirmation, suffit.
const BEAT_LOOKBACK_S: f32 = 1.0;
const COOLDOWN_S: f32 = 12.0;
/// Pendant le Cooldown, une absence de basses (court terme) de cette durée réarme…
const REARM_S: f32 = 0.75;
/// … mais le drop suivant doit être au moins N fois plus fort que le précédent.
const OVERRIDE: f32 = 4.0;
const WARMUP_S: f32 = 5.0;
/// −60 dBFS.
const SILENCE_RMS: f32 = 1e-3;
const SILENCE_MIN_S: f32 = 1.0;
/// Part minimale des basses dans le spectre au retour (écarte la parole et les contenus
/// sans basses, sans bloquer les intros pauvres en basses).
const MIN_BASS_SHARE: f32 = 0.1;
/// Impulsion de beat considérée comme un beat récent.
const RECENT_BEAT_PULSE: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropOut {
    pub state: DetectorState,
    pub drop: Option<DropEvent>,
}

/// Retour des basses en cours de confirmation.
#[derive(Clone, Copy, Debug)]
struct Pending {
    start_ms: u64,
    hops: u32,
    beat: bool,
    /// Plus fort rapport `B_s / (seuil · B_ref)` observé depuis le début du retour.
    peak_bass: f32,
}

pub struct DropDetector {
    hop_secs: f32,
    state: DetectorState,
    /// Sauts passés dans l'état courant (en Normal : sauts consécutifs en condition de Breakdown).
    counter: u32,
    silent_hops: u32,
    /// Sauts consécutifs d'énergie effondrée pendant un Breakdown, ou de basses absentes
    /// pendant un Cooldown.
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
    /// Sauts depuis le dernier beat détecté.
    since_beat: u32,
    pending: Option<Pending>,
    /// Force du dernier drop émis.
    last_strength: f32,
    /// Force minimale exigée du prochain drop (non nulle après un réarmement en Cooldown).
    min_strength: f32,
    /// Sauts du Breakdown réarmé pendant lesquels `min_strength` s'applique : le reste
    /// du Cooldown d'origine, après quoi c'est un Breakdown ordinaire.
    override_hops: u32,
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
            since_beat: u32::MAX,
            pending: None,
            last_strength: 0.0,
            min_strength: 0.0,
            override_hops: 0,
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
        if matches!(state, DetectorState::Normal | DetectorState::WarmUp) {
            self.min_strength = 0.0;
        }
        self.state = state;
        self.counter = 0;
        self.gap_hops = 0;
        self.pending = None;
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
        // Beat de référence : la confirmation d'un drop ne dépend pas de la sensibilité.
        self.since_beat = if beat.onset_ref {
            0
        } else {
            self.since_beat.saturating_add(1)
        };

        let mut drop = None;
        self.counter = self.counter.saturating_add(1);
        match self.state {
            DetectorState::WarmUp => {
                if self.counter >= self.hops(WARMUP_S) {
                    self.enter(DetectorState::Normal);
                }
            }
            DetectorState::Normal => {
                // Moyen terme, ou court terme pour les coupures brèves juste avant un drop.
                let low = self.b_m < BREAKDOWN_FRACTION * self.b_ref
                    || self.b_s < BREAKDOWN_FRACTION * self.b_ref;
                if !low {
                    self.rearm_blocked = false;
                }
                // Un breakdown musical garde de l'énergie ; une pause quasi muette n'en est pas un.
                let sounding = self.e_s >= BREAKDOWN_MIN_ENERGY * self.e_l;
                if low && sounding && !self.rearm_blocked {
                    if self.counter >= self.hops(BREAKDOWN_MIN_S) {
                        self.enter(DetectorState::Breakdown);
                    }
                } else {
                    self.counter = 0;
                }
            }
            DetectorState::Breakdown => drop = self.breakdown(t_ms, beat, ratio),
            DetectorState::Cooldown => {
                // Nouvelle absence de basses : réarmement pour un drop bien plus fort
                // (montée prise à tort pour un drop, suivie du vrai drop).
                let low = self.b_s < BREAKDOWN_FRACTION * self.b_ref;
                let sounding = self.e_s >= BREAKDOWN_MIN_ENERGY * self.e_l;
                if low && sounding {
                    self.gap_hops += 1;
                } else {
                    self.gap_hops = 0;
                }
                if self.gap_hops >= self.hops(REARM_S) {
                    let left = self.hops(COOLDOWN_S).saturating_sub(self.counter);
                    self.enter(DetectorState::Breakdown);
                    self.min_strength = OVERRIDE * self.last_strength;
                    self.override_hops = left;
                } else if self.counter >= self.hops(COOLDOWN_S) {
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

    /// Breakdown : un retour des basses démarre une confirmation, tenue tant que l'énergie
    /// reste haute, que les basses dominent et ne retombent pas ; émis s'il tient
    /// `CONFIRM_S` (`FAST_CONFIRM_S` pour un retour franc) avec un beat.
    fn breakdown(&mut self, t_ms: u64, beat: &BeatOut, ratio: f32) -> Option<DropEvent> {
        // Fin du Cooldown d'origine : l'exigence renforcée tombe.
        if self.min_strength > 0.0 && self.counter >= self.override_hops {
            self.min_strength = 0.0;
        }
        let bass_back = self.b_s > ratio * self.b_ref;
        let energy_up = self.e_s > ENERGY_RATIO * self.e_l;
        let bassy = self.share >= MIN_BASS_SHARE;
        let sustained = self.b_s >= SUSTAIN_FRACTION * self.b_ref;
        let held = energy_up && bassy && sustained;
        if held && (self.pending.is_some() || bass_back) {
            let bass = self.b_s / (ratio * self.b_ref);
            let lookback = self.since_beat <= self.hops(BEAT_LOOKBACK_S);
            let p = self.pending.get_or_insert(Pending {
                start_ms: t_ms,
                hops: 0,
                beat: lookback,
                peak_bass: bass,
            });
            p.hops += 1;
            p.beat |= beat.onset_ref || beat.pulse_ref >= RECENT_BEAT_PULSE;
            p.peak_bass = p.peak_bass.max(bass);
            let p = *p;
            let strength = p.peak_bass * self.e_s / (ENERGY_RATIO * self.e_l);
            let confirm_s = if p.peak_bass >= FAST_BASS {
                FAST_CONFIRM_S
            } else {
                CONFIRM_S
            };
            if p.hops >= self.hops(confirm_s) && p.beat && strength >= self.min_strength {
                self.last_strength = strength;
                self.enter(DetectorState::Cooldown);
                return Some(DropEvent {
                    t_ms: p.start_ms,
                    intensity: (1.0 - 1.0 / strength).clamp(0.0, 1.0),
                });
            }
            return None;
        }
        if self.pending.take().is_some() {
            // Retour avorté : on reste en Breakdown.
            return None;
        }
        if self.counter >= self.hops(BREAKDOWN_TIMEOUT_S) {
            self.rearm_blocked = true;
            self.enter(DetectorState::Normal);
            return None;
        }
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
        None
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
        self.share += c(TAU_SHARE) * (share - self.share);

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
