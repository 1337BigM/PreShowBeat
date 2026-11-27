mod support;

use psb_core::{BeatDetector, HOP, SpectrumAnalyzer};
use support::{Gen, SR, gain_db, mix};

const HOP_SECS: f32 = HOP as f32 / SR as f32;

/// Instants (s) des onsets détectés.
fn onsets(samples: &[f32], k: f32) -> Vec<f32> {
    let mut spec = SpectrumAnalyzer::new(SR);
    let layout = spec.layout().clone();
    let mut beat = BeatDetector::new(HOP_SECS);
    let mut out = Vec::new();
    let mut i = 0usize;
    spec.push(samples, |raw| {
        let b = beat.process(raw, &layout, k);
        // L'horodatage d'une trame est la fin de sa fenêtre.
        if b.onset {
            out.push(((psb_core::FFT_SIZE + i * HOP) as f32) / SR as f32);
        }
        i += 1;
    });
    out
}

fn after(ts: &[f32], t0: f32) -> usize {
    ts.iter().filter(|&&t| t >= t0).count()
}

#[test]
fn counts_kicks_at_120_bpm() {
    let g = Gen::new(SR);
    let n = after(&onsets(&g.kicks(120.0, 10.0, 0.6), 2.0), 1.0);
    assert!((17..=19).contains(&n), "{n} onsets");
}

#[test]
fn counts_kicks_over_steady_bass() {
    let g = Gen::new(SR);
    let n = after(&onsets(&g.edm_verse(10.0), 2.0), 1.0);
    // 128 BPM : kicks à 1,17 s … 9,84 s ⇒ 19
    assert!((18..=20).contains(&n), "{n} onsets");
}

#[test]
fn no_onsets_on_steady_tone_or_noise() {
    let g = Gen::new(SR);
    assert_eq!(after(&onsets(&g.sine(55.0, 10.0, 0.4), 2.0), 1.0), 0);
    assert_eq!(after(&onsets(&g.noise(10.0, 0.3, 5), 2.0), 1.0), 0);
}

#[test]
fn refractory_blocks_double_triggers() {
    let g = Gen::new(SR);
    let ts = onsets(&g.edm_verse(10.0), 1.0);
    assert!(ts.windows(2).all(|w| w[1] - w[0] >= 0.1 - 1e-4), "{ts:?}");
}

#[test]
fn quiet_kicks_are_still_counted() {
    let g = Gen::new(SR);
    let mut x = g.kicks(120.0, 10.0, 0.6);
    gain_db(&mut x, -35.0);
    let n = after(&onsets(&x, 2.0), 1.0);
    assert!((17..=19).contains(&n), "{n} onsets");
}

#[test]
fn higher_sensitivity_finds_more_onsets_on_soft_kicks() {
    let g = Gen::new(SR);
    let mut kicks = g.kicks(120.0, 10.0, 0.6);
    gain_db(&mut kicks, -30.0);
    let x = mix(&[&kicks, &g.band_noise(10.0, 30.0, 150.0, 0.02, 9)]);
    let (soft, strict) = (after(&onsets(&x, 1.0), 1.0), after(&onsets(&x, 3.0), 1.0));
    assert!(soft >= strict, "k=1 : {soft}, k=3 : {strict}");
}

/// k du seuil pour une sensibilité donnée (même formule que l'analyseur).
fn k_for(sensitivity: f32) -> f32 {
    psb_core::AnalysisSettings {
        sensitivity,
        ..Default::default()
    }
    .k_beat()
}

/// Kicks à 128 BPM de plus en plus faibles (−6 à −30 dB, 3 s par palier) sur une ligne de
/// basse continue : plus la sensibilité est haute, plus les kicks faibles sont comptés.
fn fading_kicks_over_bass_line() -> Vec<f32> {
    let g = Gen::new(SR);
    let mut kicks = Vec::new();
    for db in [-6.0f32, -12.0, -18.0, -24.0, -30.0] {
        let mut part = g.kicks(128.0, 3.0, 0.6);
        gain_db(&mut part, db);
        kicks.extend(part);
    }
    let secs = kicks.len() as f32 / SR as f32;
    mix(&[&kicks, &g.sine(55.0, secs, 0.3)])
}

#[test]
fn sensitivity_increases_onsets() {
    let x = fading_kicks_over_bass_line();
    let count = |s: f32| after(&onsets(&x, k_for(s)), 1.0);
    let (low, mid, high) = (count(0.2), count(0.5), count(0.8));
    assert!(
        low <= mid && mid <= high,
        "0.2 : {low}, 0.5 : {mid}, 0.8 : {high}"
    );
    assert!(high >= low + 3, "0.2 : {low}, 0.8 : {high}");
}
