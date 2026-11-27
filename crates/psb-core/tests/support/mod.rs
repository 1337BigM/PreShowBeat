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
