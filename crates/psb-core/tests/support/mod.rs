//! Générateurs de signaux synthétiques déterministes pour les tests.
#![allow(dead_code)]

use std::f32::consts::TAU;

pub const SR: u32 = 48_000;

/// Générateur lié à une fréquence d'échantillonnage.
#[derive(Clone, Copy)]
pub struct Gen {
    pub sr: u32,
}

/// LCG déterministe (Numerical Recipes), sortie dans [-1, 1].
pub struct Lcg(u32);
impl Lcg {
    pub fn new(seed: u32) -> Self {
        Lcg(seed.wrapping_mul(2_654_435_761).wrapping_add(1))
    }
    pub fn next_f32(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
    }
    pub fn unit(&mut self) -> f32 {
        (self.next_f32() + 1.0) * 0.5
    }
}

impl Gen {
    pub fn new(sr: u32) -> Self {
        Gen { sr }
    }
    fn n(&self, secs: f32) -> usize {
        (secs * self.sr as f32).round() as usize
    }
    pub fn silence(&self, secs: f32) -> Vec<f32> {
        vec![0.0; self.n(secs)]
    }
    pub fn sine(&self, freq: f32, secs: f32, amp: f32) -> Vec<f32> {
        let sr = self.sr as f32;
        (0..self.n(secs))
            .map(|i| amp * (TAU * freq * i as f32 / sr).sin())
            .collect()
    }
    pub fn noise(&self, secs: f32, amp: f32, seed: u32) -> Vec<f32> {
        let mut r = Lcg::new(seed);
        (0..self.n(secs)).map(|_| amp * r.next_f32()).collect()
    }
    /// Somme de 40 sinus de fréquences tirées dans [lo, hi], phases aléatoires.
    pub fn band_noise(&self, secs: f32, lo_hz: f32, hi_hz: f32, amp: f32, seed: u32) -> Vec<f32> {
        let mut r = Lcg::new(seed);
        let partials: Vec<(f32, f32)> = (0..40)
            .map(|_| (lo_hz + (hi_hz - lo_hz) * r.unit(), TAU * r.unit()))
            .collect();
        let sr = self.sr as f32;
        let scale = amp / (40f32).sqrt();
        (0..self.n(secs))
            .map(|i| {
                let t = i as f32 / sr;
                scale
                    * partials
                        .iter()
                        .map(|(f, p)| (TAU * f * t + p).sin())
                        .sum::<f32>()
            })
            .collect()
    }
    /// Kick : sinus glissant de 55 à 45 Hz, enveloppe exponentielle (~150 ms audible).
    pub fn kicks(&self, bpm: f32, secs: f32, amp: f32) -> Vec<f32> {
        let sr = self.sr as f32;
        let period = (60.0 / bpm * sr).round() as usize;
        let len = (0.3 * sr) as usize;
        let mut out = vec![0.0; self.n(secs)];
        let mut start = 0;
        while start < out.len() {
            let mut phase = 0.0f32;
            for k in 0..len.min(out.len() - start) {
                let t = k as f32 / sr;
                let f = 45.0 + 10.0 * (-t * 20.0).exp();
                phase += TAU * f / sr;
                // Fondu de 20 ms en fin de kick : pas de clic de troncature.
                let fade = ((len - k) as f32 / (0.02 * sr)).min(1.0);
                out[start + k] += amp * fade * (-t * 20.0).exp() * phase.sin();
            }
            start += period;
        }
        out
    }
    /// Enveloppe des kicks (1 au départ de chaque kick, décroissance exp.).
    pub fn kick_env(&self, bpm: f32, secs: f32) -> Vec<f32> {
        let sr = self.sr as f32;
        let period = (60.0 / bpm * sr).round() as usize;
        (0..self.n(secs))
            .map(|i| (-((i % period) as f32 / sr) * 8.0).exp())
            .collect()
    }
    /// Basse continue « sidechainée » : elle s'efface sous chaque kick, comme en production EDM.
    pub fn sidechained_bass(&self, freq: f32, bpm: f32, secs: f32, amp: f32) -> Vec<f32> {
        let env = self.kick_env(bpm, secs);
        self.sine(freq, secs, amp)
            .into_iter()
            .zip(env)
            .map(|(x, e)| x * (1.0 - 0.85 * e))
            .collect()
    }
    pub fn edm_verse(&self, secs: f32) -> Vec<f32> {
        mix(&[
            &self.kicks(128.0, secs, 0.5),
            &self.sidechained_bass(55.0, 128.0, secs, 0.3),
            &self.band_noise(secs, 6000.0, 12000.0, 0.05, 7),
        ])
    }
    pub fn edm_breakdown(&self, secs: f32) -> Vec<f32> {
        mix(&[
            &self.band_noise(secs, 300.0, 2000.0, 0.2, 11),
            &self.band_noise(secs, 6000.0, 12000.0, 0.05, 7),
        ])
    }
    pub fn edm_drop(&self, secs: f32) -> Vec<f32> {
        mix(&[
            &self.kicks(128.0, secs, 0.7),
            &self.sidechained_bass(55.0, 128.0, secs, 0.45),
            &self.band_noise(secs, 6000.0, 12000.0, 0.05, 7),
        ])
    }
    /// Scénario classique : couplet 20 s → breakdown 8 s → drop 10 s (drop attendu à 28 s).
    pub fn classic(&self) -> Vec<f32> {
        concat(vec![
            self.edm_verse(20.0),
            self.edm_breakdown(8.0),
            self.edm_drop(10.0),
        ])
    }
}

/// Voix parlée synthétique (podcast) : phrases de 3 à 5 s, fondamentale `f0` ±10 %,
/// harmoniques en 1/n jusqu'à 4 kHz, syllabes à 4 Hz, pauses de 2,5 s à −50 dBFS.
pub fn voice(sr: u32, secs: f32, f0: f32, seed: u32) -> Vec<f32> {
    let srf = sr as f32;
    let mut r = Lcg::new(seed);
    let n = (secs * srf) as usize;
    let mut out = vec![0.0f32; n];
    let mut t0 = 0usize;
    let mut phase = [0.0f32; 30];
    while t0 < n {
        let plen = ((3.0 + 2.0 * r.unit()) * srf) as usize;
        let f = f0 * (0.9 + 0.2 * r.unit());
        for k in 0..plen.min(n - t0) {
            let t = k as f32 / srf;
            let syll = (0.5 - 0.5 * (TAU * 4.0 * t).cos()).powi(2);
            let mut s = 0.0;
            for (h, ph) in phase.iter_mut().enumerate().skip(1) {
                let fh = f * h as f32 * (1.0 + 0.03 * (TAU * 0.7 * t).sin());
                if fh > 4000.0 {
                    break;
                }
                *ph += TAU * fh / srf;
                s += ph.sin() / h as f32;
            }
            out[t0 + k] = 0.15 * syll * s;
        }
        t0 += plen;
        let pause = (2.5 * srf) as usize;
        for k in 0..pause.min(n.saturating_sub(t0)) {
            out[t0 + k] = 0.003 * r.next_f32();
        }
        t0 += pause;
    }
    out
}

pub fn mix(parts: &[&[f32]]) -> Vec<f32> {
    let len = parts.iter().map(|p| p.len()).max().unwrap_or(0);
    let mut out = vec![0.0; len];
    for p in parts {
        for (o, x) in out.iter_mut().zip(p.iter()) {
            *o += x;
        }
    }
    out
}

pub fn concat(parts: Vec<Vec<f32>>) -> Vec<f32> {
    parts.into_iter().flatten().collect()
}

pub fn gain_db(x: &mut [f32], db: f32) {
    let g = 10f32.powf(db / 20.0);
    x.iter_mut().for_each(|s| *s *= g);
}

use psb_core::{AnalysisFrame, AnalysisSettings, Analyzer};

/// Pousse `samples` par blocs de 480 dans un `Analyzer` ; appelle
/// `on_track_changed` aux instants `track_changes_s`.
pub fn run_with(
    sr: u32,
    samples: &[f32],
    track_changes_s: &[f32],
    settings: AnalysisSettings,
) -> Vec<AnalysisFrame> {
    let mut a = Analyzer::new(sr, settings);
    let mut frames = Vec::new();
    let mut changes: Vec<usize> = track_changes_s
        .iter()
        .map(|t| (t * sr as f32) as usize)
        .collect();
    changes.sort_unstable();
    let mut next = 0;
    for (ci, chunk) in samples.chunks(480).enumerate() {
        while next < changes.len() && changes[next] <= ci * 480 {
            a.on_track_changed();
            next += 1;
        }
        a.push_samples(chunk, |_, f| frames.push(f.clone()));
    }
    frames
}

pub fn run(samples: &[f32], track_changes_s: &[f32]) -> Vec<AnalysisFrame> {
    run_with(SR, samples, track_changes_s, AnalysisSettings::default())
}

/// Instants (s) des drops.
pub fn drops(frames: &[AnalysisFrame]) -> Vec<f32> {
    frames
        .iter()
        .filter_map(|f| f.drop.map(|d| d.t_ms as f32 / 1000.0))
        .collect()
}

pub fn assert_one_drop_near(frames: &[AnalysisFrame], expected_s: f32) {
    let d = drops(frames);
    assert_eq!(d.len(), 1, "drops : {d:?}");
    assert!(
        (d[0] - expected_s).abs() <= 1.5,
        "drop à {} au lieu de {expected_s}",
        d[0]
    );
}
