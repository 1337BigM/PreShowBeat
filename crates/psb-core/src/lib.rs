//! Cœur d'analyse audio de PreShowBeat.
//!
//! Bibliothèque pure : aucune dépendance OS, réseau ou UI. L'horloge est le
//! compteur d'échantillons.

mod bands;
mod downmix;
mod spectrum;

pub use bands::{BandLayout, FFT_SIZE, HOP, N_BANDS};
pub use downmix::downmix_interleaved;
pub use spectrum::{RawBands, SpectrumAnalyzer};
