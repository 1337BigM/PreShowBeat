//! Cœur d'analyse audio de PreShowBeat.
//!
//! Bibliothèque pure : aucune dépendance OS, réseau ou UI. L'horloge est le
//! compteur d'échantillons.

mod agc;
mod bands;
mod downmix;
mod frame;
mod settings;
mod spectrum;

pub use agc::{Agc, AgcOut};
pub use bands::{BandLayout, FFT_SIZE, HOP, N_BANDS};
pub use downmix::downmix_interleaved;
pub use frame::{AnalysisFrame, DetectorState, DropEvent};
pub use settings::AnalysisSettings;
pub use spectrum::{RawBands, SpectrumAnalyzer};
