//! Découpage logarithmique du spectre en bandes.

use std::ops::Range;

/// Nombre de bandes du spectre.
pub const N_BANDS: usize = 64;
/// Taille de la FFT (~43 ms à 48 kHz).
pub const FFT_SIZE: usize = 2048;
/// Saut entre deux analyses (~10,7 ms à 48 kHz).
pub const HOP: usize = 512;

const F_LO: f32 = 30.0;
const F_HI: f32 = 16_000.0;

/// Correspondance bandes → bins FFT.
///
/// Les bandes sont contiguës et couvrent chacune au moins un bin. Dans le grave,
/// où une bande logarithmique est plus étroite qu'un bin, la bande est
/// repoussée vers le haut : les premières bandes font donc un bin chacune.
#[derive(Clone, Debug, PartialEq)]
pub struct BandLayout {
    pub ranges: Vec<Range<usize>>,
    pub centers_hz: Vec<f32>,
}

impl BandLayout {
    pub fn new(sample_rate: u32) -> Self {
        let df = sample_rate as f32 / FFT_SIZE as f32;
        let max_bin = FFT_SIZE / 2 + 1;
        let ratio = F_HI / F_LO;
        let mut ranges = Vec::with_capacity(N_BANDS);
        let mut start = (F_LO / df).ceil().max(1.0) as usize;
        for k in 0..N_BANDS {
            let edge_hz = F_LO * ratio.powf((k + 1) as f32 / N_BANDS as f32);
            let end = ((edge_hz / df).round() as usize)
                .max(start + 1)
                .min(max_bin);
            ranges.push(start..end);
            start = end;
        }
        let centers_hz = ranges
            .iter()
            .map(|r| (r.start + r.end - 1) as f32 * 0.5 * df)
            .collect();
        BandLayout { ranges, centers_hz }
    }

    /// Bandes dont le centre est dans `[lo_hz, hi_hz[`.
    pub fn indices_between(&self, lo_hz: f32, hi_hz: f32) -> Range<usize> {
        let first = self
            .centers_hz
            .iter()
            .position(|&c| c >= lo_hz)
            .unwrap_or(N_BANDS);
        let last = self
            .centers_hz
            .iter()
            .position(|&c| c >= hi_hz)
            .unwrap_or(N_BANDS);
        first..last.max(first)
    }
}
