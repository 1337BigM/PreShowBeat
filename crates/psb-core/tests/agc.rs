mod support;

use psb_core::{
    Agc, AgcOut, AnalysisFrame, AnalysisSettings, DetectorState, DropEvent, HOP, N_BANDS,
    SpectrumAnalyzer,
};
use support::{Gen, SR, concat, gain_db};

const HOP_SECS: f32 = HOP as f32 / SR as f32;
/// −60 dBFS.
const SILENCE_RMS: f32 = 1e-3;

fn agc_run(samples: &[f32], settings: AnalysisSettings) -> Vec<AgcOut> {
    let mut spec = SpectrumAnalyzer::new(SR);
    let layout = spec.layout().clone();
    let mut agc = Agc::new(HOP_SECS, &settings);
    let mut out = Vec::new();
    spec.push(samples, |raw| {
        out.push(agc.process(raw, &layout, raw.rms < SILENCE_RMS))
    });
    out
}

fn mean_bass(outs: &[AgcOut]) -> f32 {
    outs.iter().map(|o| o.bass).sum::<f32>() / outs.len() as f32
}

fn hops_in(secs: f32) -> usize {
    (secs / HOP_SECS) as usize
}

#[test]
fn settings_mapping_matches_spec() {
    let s = AnalysisSettings::default();
    assert_eq!(
        (s.sensitivity, s.drop_threshold, s.smoothing),
        (0.5, 0.4, 0.25)
    );
    assert!((s.k_beat() - 2.0).abs() < 1e-6);
    assert!((s.drop_ratio() - 1.46).abs() < 1e-6);
    assert!((s.release_ms() - 145.0).abs() < 1e-3);
    assert_eq!(
        AnalysisSettings {
            sensitivity: 7.0,
            ..s
        }
        .clamped()
        .sensitivity,
        1.0
    );
    assert_eq!(
        AnalysisSettings {
            smoothing: -1.0,
            ..s
        }
        .clamped()
        .smoothing,
        0.0
    );
    assert_eq!(
        AnalysisSettings {
            drop_threshold: f32::NAN,
            ..s
        }
        .clamped()
        .drop_threshold,
        0.4
    );
}

#[test]
fn output_is_loudness_invariant_after_settling() {
    let g = Gen::new(SR);
    let loud = g.edm_verse(12.0);
    let mut quiet = loud.clone();
    gain_db(&mut quiet, -20.0);
    let tail = hops_in(2.0);
    let a = agc_run(&loud, AnalysisSettings::default());
    let b = agc_run(&quiet, AnalysisSettings::default());
    let (ma, mb) = (
        mean_bass(&a[a.len() - tail..]),
        mean_bass(&b[b.len() - tail..]),
    );
    assert!(ma > 0.3, "basses trop faibles : {ma}");
    assert!((ma - mb).abs() <= 0.15 * ma, "0 dB : {ma}, −20 dB : {mb}");
}

#[test]
fn values_stay_in_unit_range() {
    let g = Gen::new(SR);
    for o in agc_run(&g.classic(), AnalysisSettings::default()) {
        for v in [o.bass, o.mid, o.high, o.energy] {
            assert!((0.0..=1.0).contains(&v), "valeur hors bornes : {v}");
        }
    }
}

#[test]
fn reference_is_frozen_during_silence() {
    let g = Gen::new(SR);
    let x = concat(vec![g.edm_verse(10.0), g.silence(5.0), g.edm_verse(2.0)]);
    let outs = agc_run(&x, AnalysisSettings::default());
    let before = mean_bass(&outs[hops_in(9.0)..hops_in(10.0)]);
    let after = mean_bass(&outs[hops_in(15.1)..hops_in(16.1)]);
    assert!(after <= 1.2 * before, "avant : {before}, après : {after}");
}

#[test]
fn release_follows_smoothing() {
    let g = Gen::new(SR);
    let x = concat(vec![g.kicks(30.0, 1.0, 0.8), g.silence(1.0)]);
    let fall = |smoothing: f32| {
        let outs = agc_run(
            &x,
            AnalysisSettings {
                smoothing,
                ..Default::default()
            },
        );
        let (peak_i, peak) = outs.iter().enumerate().fold((0, 0.0f32), |acc, (i, o)| {
            if o.bass > acc.1 { (i, o.bass) } else { acc }
        });
        outs[peak_i..]
            .iter()
            .position(|o| o.bass < 0.1 * peak)
            .expect("redescend")
    };
    assert!(
        fall(1.0) > fall(0.0),
        "lent : {}, rapide : {}",
        fall(1.0),
        fall(0.0)
    );
}

#[test]
fn bands_u8_follow_bass_content() {
    let g = Gen::new(SR);
    let outs = agc_run(&g.sine(55.0, 3.0, 0.5), AnalysisSettings::default());
    let last = outs.last().unwrap();
    let low: u32 = last.bands[..8].iter().map(|&b| b as u32).sum();
    let high: u32 = last.bands[N_BANDS - 8..].iter().map(|&b| b as u32).sum();
    assert!(low > high, "grave {low} contre aigu {high}");
}

#[test]
fn frame_serializes_state_lowercase() {
    let f = AnalysisFrame {
        t_ms: 12,
        bands: [0; N_BANDS],
        bass: 0.5,
        mid: 0.0,
        high: 0.0,
        energy: 0.0,
        beat: 1.0,
        drop: Some(DropEvent {
            t_ms: 12,
            intensity: 0.9,
        }),
        state: DetectorState::WarmUp,
    };
    let json = serde_json::to_value(&f).unwrap();
    assert_eq!(json["state"], "warmup");
    assert_eq!(json["bands"].as_array().unwrap().len(), N_BANDS);
    assert_eq!(
        serde_json::to_value(DetectorState::Breakdown).unwrap(),
        "breakdown"
    );
}

/// Vérification en direct (J2) : en silence depuis le démarrage, les barres doivent être vides.
#[test]
fn silence_from_start_shows_nothing() {
    let outs = agc_run(&Gen::new(SR).silence(3.0), AnalysisSettings::default());
    let last = outs.last().unwrap();
    assert!(last.bands.iter().all(|&b| b == 0), "{:?}", &last.bands[..8]);
    assert_eq!((last.bass, last.energy), (0.0, 0.0));
}

#[test]
fn bars_fall_to_zero_when_music_stops() {
    let g = Gen::new(SR);
    let outs = agc_run(
        &concat(vec![g.edm_verse(5.0), g.silence(2.0)]),
        AnalysisSettings::default(),
    );
    let last = outs.last().unwrap();
    assert!(last.bands.iter().all(|&b| b < 5), "{:?}", &last.bands[..8]);
    assert!(last.bass < 0.02, "bass = {}", last.bass);
}

#[test]
fn very_low_noise_floor_is_not_full_scale() {
    // Bruit de fond à −70 dBFS (sous le seuil de silence) : rien ne s'affiche.
    let mut x = Gen::new(SR).noise(3.0, 1.0, 9);
    gain_db(&mut x, -70.0);
    let outs = agc_run(&x, AnalysisSettings::default());
    assert!(outs.last().unwrap().bands.iter().all(|&b| b == 0));
}
