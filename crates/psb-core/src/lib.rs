//! Cœur d'analyse audio de PreShowBeat.
//!
//! Bibliothèque pure : aucune dépendance OS, réseau ou UI. L'horloge est le
//! compteur d'échantillons.

mod agc;
mod analyzer;
mod bands;
mod beat;
mod downmix;
mod drop;
mod frame;
mod settings;
mod spectrum;
mod trace;

pub use agc::{Agc, AgcOut};
pub use analyzer::Analyzer;
pub use bands::{BandLayout, FFT_SIZE, HOP, N_BANDS};
pub use beat::{BeatDetector, BeatOut};
pub use downmix::downmix_interleaved;
pub use drop::{DropDetector, DropOut};
pub use frame::{AnalysisFrame, DetectorState, DropEvent};
pub use settings::{
    AnalysisPatch, AnalysisSettings, COUNTDOWN_SECS, IdleMode, Layout, MAX_END_CHARS,
    MAX_TITLE_CHARS, Settings, SettingsPatch, VisualPatch, VisualSettings, clean_text,
    is_hex_color,
};
pub use spectrum::{GLITCH_LEVEL, RawBands, SpectrumAnalyzer};
pub use trace::{TraceError, TraceHeader, TraceReader, TraceRecord, TraceWriter};
