mod support;

use psb_core::{AnalysisFrame, AnalysisSettings, Analyzer, DetectorState, RawBands};
use support::{Gen, SR, assert_one_drop_near, concat, run, run_with};

fn push_in_chunks(samples: &[f32], chunk: usize) -> Vec<AnalysisFrame> {
    let mut a = Analyzer::new(SR, AnalysisSettings::default());
    let mut out = Vec::new();
    for c in samples.chunks(chunk) {
        a.push_samples(c, |_, f| out.push(f.clone()));
    }
    out
}

fn is_finite(f: &AnalysisFrame) -> bool {
    [f.bass, f.mid, f.high, f.energy, f.beat]
        .iter()
        .all(|v| v.is_finite())
        && f.drop.is_none_or(|d| d.intensity.is_finite())
}

// Review Focus 4
#[test]
fn chunk_size_does_not_change_output() {
    let x = Gen::new(SR).classic();
    let reference = push_in_chunks(&x, 480);
    for chunk in [1, 441, 4096] {
        assert!(push_in_chunks(&x, chunk) == reference, "blocs de {chunk}");
    }
}

// Review Focus 1
#[test]
fn works_at_44100() {
    let g = Gen::new(44_100);
    let f = run_with(44_100, &g.classic(), &[], AnalysisSettings::default());
    assert_one_drop_near(&f, 28.0);
    let k = run_with(
        44_100,
        &g.kicks(120.0, 10.0, 0.6),
        &[],
        AnalysisSettings::default(),
    );
    let onsets = k.iter().filter(|f| f.t_ms >= 1000 && f.beat == 1.0).count();
    assert!((17..=19).contains(&onsets), "{onsets} onsets");
}

// Review Focus 2
#[test]
fn non_finite_samples_do_not_poison_state() {
    let g = Gen::new(SR);
    let mut x = g.classic();
    let start = 10 * SR as usize;
    for (i, s) in x[start..start + SR as usize / 2].iter_mut().enumerate() {
        *s = match i % 4 {
            0 => f32::NAN,
            1 => f32::INFINITY,
            2 => -4.0,
            _ => f32::NEG_INFINITY,
        };
    }
    let f = run(&x, &[]);
    assert!(f.iter().filter(|f| f.t_ms >= 11_500).all(is_finite));
    assert_one_drop_near(&f, 28.0);
}

#[test]
fn identical_input_gives_identical_frames() {
    let x = Gen::new(SR).classic();
    assert!(run(&x, &[]) == run(&x, &[]));
}

#[test]
fn process_raw_matches_push_samples() {
    let x = Gen::new(SR).classic();
    let mut live = Analyzer::new(SR, AnalysisSettings::default());
    let mut raws: Vec<RawBands> = Vec::new();
    let mut frames = Vec::new();
    live.push_samples(&x, |r, f| {
        raws.push(r.clone());
        frames.push(f.clone());
    });
    let mut replay = Analyzer::new(SR, AnalysisSettings::default());
    let replayed: Vec<AnalysisFrame> = raws.iter().map(|r| replay.process_raw(r)).collect();
    assert!(replayed == frames);
}

#[test]
fn settings_change_applies_without_reset() {
    let x = Gen::new(SR).edm_verse(10.0);
    let mut a = Analyzer::new(SR, AnalysisSettings::default());
    let mut last = None;
    a.push_samples(&x, |_, f| last = Some(f.state));
    assert_eq!(last, Some(DetectorState::Normal));
    a.set_settings(AnalysisSettings {
        sensitivity: 1.0,
        drop_threshold: 1.0,
        smoothing: 1.0,
    });
    a.push_samples(&Gen::new(SR).edm_verse(0.5), |_, f| last = Some(f.state));
    assert_eq!(last, Some(DetectorState::Normal));
}

#[test]
fn higher_drop_threshold_can_suppress_a_drop() {
    let x = concat(vec![
        Gen::new(SR).edm_verse(20.0),
        Gen::new(SR).edm_breakdown(8.0),
        Gen::new(SR).edm_drop(10.0),
    ]);
    let strict = run_with(
        SR,
        &x,
        &[],
        AnalysisSettings {
            drop_threshold: 1.0,
            ..Default::default()
        },
    );
    let loose = run_with(
        SR,
        &x,
        &[],
        AnalysisSettings {
            drop_threshold: 0.0,
            ..Default::default()
        },
    );
    let count = |f: &[AnalysisFrame]| f.iter().filter(|f| f.drop.is_some()).count();
    assert!(count(&strict) <= count(&loose));
    assert_eq!(count(&loose), 1);
}

fn mean_band(f: &AnalysisFrame) -> f32 {
    f.bands.iter().map(|&b| b as f32).sum::<f32>() / f.bands.len() as f32
}

fn hop_at(secs: f32) -> usize {
    (secs / (psb_core::HOP as f32 / SR as f32)) as usize
}

/// Revue finale : un glitch (NaN/inf/valeurs aberrantes) ne doit pas assombrir le visuel ensuite.
#[test]
fn glitch_does_not_darken_bands_afterwards() {
    let clean = Gen::new(SR).edm_verse(30.0);
    let mut glitched = clean.clone();
    let start = 10 * SR as usize;
    for (i, s) in glitched[start..start + SR as usize / 2]
        .iter_mut()
        .enumerate()
    {
        *s = match i % 4 {
            0 => f32::NAN,
            1 => f32::INFINITY,
            2 => -4.0,
            _ => f32::NEG_INFINITY,
        };
    }
    let (a, b) = (run(&clean, &[]), run(&glitched, &[]));
    for t in [11.0, 12.0, 14.0, 18.0] {
        let (ma, mb) = (mean_band(&a[hop_at(t)]), mean_band(&b[hop_at(t)]));
        assert!(
            (ma - mb).abs() <= 0.2 * ma,
            "t={t} s : propre {ma}, glitch {mb}"
        );
        let (ba, bb) = (a[hop_at(t)].bass, b[hop_at(t)].bass);
        assert!(
            (ba - bb).abs() <= 0.2 * ba,
            "t={t} s : basses propre {ba}, glitch {bb}"
        );
    }
}

#[test]
fn isolated_huge_spike_does_not_darken_bands() {
    let clean = Gen::new(SR).edm_verse(20.0);
    let mut spiked = clean.clone();
    // Rafale de 5 ms à +17 dBFS (pilote défaillant).
    let at = 10 * SR as usize;
    spiked[at..at + 240].iter_mut().for_each(|s| *s = 7.5);
    let (a, b) = (run(&clean, &[]), run(&spiked, &[]));
    let (ma, mb) = (mean_band(&a[hop_at(12.0)]), mean_band(&b[hop_at(12.0)]));
    assert!((ma - mb).abs() <= 0.2 * ma, "propre {ma}, pic {mb}");
}
