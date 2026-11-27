//! Analyse spectrale saut par saut.

use std::sync::Arc;

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};

use crate::bands::{BandLayout, FFT_SIZE, HOP, N_BANDS};

/// Énergies brutes d'un saut d'analyse (puissance linéaire, avant AGC).
/// C'est aussi le contenu d'un enregistrement de trace.
#[derive(Clone, Debug, PartialEq)]
pub struct RawBands {
    pub energies: [f32; N_BANDS],
    /// RMS des `FFT_SIZE` derniers échantillons.
    pub rms: f32,
    /// Vrai si la fenêtre contenait un échantillon aberrant (non fini ou > `GLITCH_LEVEL`).
    pub glitch: bool,
}

/// Au-delà (≈ +12 dBFS), un échantillon est traité comme un glitch de capture.
pub const GLITCH_LEVEL: f32 = 4.0;

/// Fenêtre glissante de `FFT_SIZE` échantillons, une FFT tous les `HOP` échantillons.
pub struct SpectrumAnalyzer {
    layout: BandLayout,
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    norm: f32,
    ring: Vec<f32>,
    pos: usize,
    total: u64,
    /// Indice (compteur `total`) du dernier échantillon aberrant.
    last_bad: Option<u64>,
    input: Vec<f32>,
    output: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
}

impl SpectrumAnalyzer {
    pub fn new(sample_rate: u32) -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(FFT_SIZE);
        let window: Vec<f32> = (0..FFT_SIZE)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT_SIZE as f32).cos())
            .collect();
        let wsum: f32 = window.iter().sum();
        SpectrumAnalyzer {
            layout: BandLayout::new(sample_rate),
            input: fft.make_input_vec(),
            output: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
            window,
            norm: 1.0 / (wsum * wsum),
            ring: vec![0.0; FFT_SIZE],
            pos: 0,
            total: 0,
            last_bad: None,
        }
    }

    pub fn layout(&self) -> &BandLayout {
        &self.layout
    }

    /// Ajoute des échantillons mono ; appelle `on_hop` à chaque saut complet.
    pub fn push(&mut self, mono: &[f32], mut on_hop: impl FnMut(&RawBands)) {
        for &x in mono {
            self.total += 1;
            let bad = !x.is_finite() || x.abs() > GLITCH_LEVEL;
            if bad {
                self.last_bad = Some(self.total);
            }
            self.ring[self.pos] = if bad { 0.0 } else { x };
            self.pos = (self.pos + 1) % FFT_SIZE;
            if self.total >= FFT_SIZE as u64 && (self.total - FFT_SIZE as u64) % HOP as u64 == 0 {
                let raw = self.analyze();
                on_hop(&raw);
            }
        }
    }

    fn analyze(&mut self) -> RawBands {
        let mut sq = 0.0f64;
        for i in 0..FFT_SIZE {
            let x = self.ring[(self.pos + i) % FFT_SIZE];
            sq += (x as f64) * (x as f64);
            self.input[i] = x * self.window[i];
        }
        self.fft
            .process_with_scratch(&mut self.input, &mut self.output, &mut self.scratch)
            .expect("tailles FFT cohérentes");
        let mut energies = [0.0f32; N_BANDS];
        for (e, r) in energies.iter_mut().zip(&self.layout.ranges) {
            *e = self.output[r.clone()]
                .iter()
                .map(|c| c.norm_sqr())
                .sum::<f32>()
                * self.norm;
        }
        let glitch = self
            .last_bad
            .is_some_and(|b| b + FFT_SIZE as u64 > self.total);
        RawBands {
            energies,
            rms: (sq / FFT_SIZE as f64).sqrt() as f32,
            glitch,
        }
    }
}
