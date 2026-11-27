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
