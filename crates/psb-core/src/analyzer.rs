//! Façade du cœur : échantillons → trames d'analyse.

use crate::agc::Agc;
use crate::bands::{BandLayout, HOP};
use crate::beat::BeatDetector;
use crate::drop::DropDetector;
use crate::frame::AnalysisFrame;
use crate::settings::AnalysisSettings;
use crate::spectrum::{RawBands, SpectrumAnalyzer};

/// Traitement d'un saut à partir des énergies brutes (commun au direct et au rejeu de trace).
struct FeatureStage {
    sample_rate: u32,
    layout: BandLayout,
    settings: AnalysisSettings,
    agc: Agc,
    beat: BeatDetector,
    drop: DropDetector,
    hop_index: u64,
}

impl FeatureStage {
    fn process(&mut self, raw: &RawBands) -> AnalysisFrame {
        let t_ms = self.hop_index * HOP as u64 * 1000 / self.sample_rate as u64;
        self.hop_index += 1;
        let corrupt =
            raw.glitch || !raw.rms.is_finite() || raw.energies.iter().any(|e| !e.is_finite());
        if corrupt {
            // Saut touché par un glitch : on maintient l'état, rien n'est appris.
            let beat = self.beat.skip();
            let agc = self.agc.hold(&self.layout);
            return AnalysisFrame {
                t_ms,
                bands: agc.bands,
                bass: agc.bass,
                mid: agc.mid,
                high: agc.high,
                energy: agc.energy,
                beat: beat.pulse,
                drop: None,
                state: self.drop.state(),
            };
        }
        let beat = self.beat.process(raw, &self.layout, self.settings.k_beat());
        let drop = self
            .drop
            .process(t_ms, raw, &self.layout, &beat, self.settings.drop_ratio());
        let agc = self.agc.process(raw, &self.layout, self.drop.is_silent());
        AnalysisFrame {
            t_ms,
            bands: agc.bands,
            bass: agc.bass,
            mid: agc.mid,
            high: agc.high,
            energy: agc.energy,
            beat: beat.pulse,
            drop: drop.drop,
            state: drop.state,
        }
    }
}

/// Point d'entrée du cœur d'analyse.
pub struct Analyzer {
    spectrum: SpectrumAnalyzer,
    stage: FeatureStage,
}

impl Analyzer {
    pub fn new(sample_rate: u32, settings: AnalysisSettings) -> Self {
        let settings = settings.clamped();
        let hop_secs = HOP as f32 / sample_rate as f32;
        let spectrum = SpectrumAnalyzer::new(sample_rate);
        let layout = spectrum.layout().clone();
        Analyzer {
            spectrum,
            stage: FeatureStage {
                sample_rate,
                layout,
                settings,
                agc: Agc::new(hop_secs, &settings),
                beat: BeatDetector::new(hop_secs),
                drop: DropDetector::new(hop_secs),
                hop_index: 0,
            },
        }
    }

    /// Ajoute des échantillons mono ; `on_hop` reçoit les énergies brutes et la trame de chaque saut.
    pub fn push_samples(
        &mut self,
        mono: &[f32],
        mut on_hop: impl FnMut(&RawBands, &AnalysisFrame),
    ) {
        // Les échantillons aberrants sont neutralisés et signalés par SpectrumAnalyzer.
        let stage = &mut self.stage;
        self.spectrum.push(mono, |raw| {
            let frame = stage.process(raw);
            on_hop(raw, &frame);
        });
    }

    /// Traite un saut déjà analysé (rejeu de trace) ; avance l'horloge d'un saut.
    pub fn process_raw(&mut self, raw: &RawBands) -> AnalysisFrame {
        self.stage.process(raw)
    }

    pub fn on_track_changed(&mut self) {
        self.stage.drop.on_track_changed();
    }

    /// Appliqué au saut suivant, sans remise à zéro de l'état.
    pub fn set_settings(&mut self, settings: AnalysisSettings) {
        let s = settings.clamped();
        self.stage.settings = s;
        self.stage.agc.set_settings(&s);
    }
}
