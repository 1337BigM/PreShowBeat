mod support;

use psb_core::{BandLayout, N_BANDS, RawBands, SpectrumAnalyzer, downmix_interleaved};
use support::{Gen, SR};

fn hops(sr: u32, samples: &[f32]) -> Vec<RawBands> {
    let mut a = SpectrumAnalyzer::new(sr);
    let mut out = Vec::new();
    a.push(samples, |r| out.push(r.clone()));
    out
}

#[test]
fn layout_has_64_contiguous_nonempty_bands() {
    let l = BandLayout::new(48_000);
    assert_eq!(l.ranges.len(), N_BANDS);
    assert_eq!(l.centers_hz.len(), N_BANDS);
    for w in l.ranges.windows(2) {
        assert_eq!(w[0].end, w[1].start);
    }
    assert!(l.ranges.iter().all(|r| r.end > r.start));
    assert!(l.centers_hz[0] >= 30.0);
    assert!(*l.centers_hz.last().unwrap() <= 16_000.0 * 1.05);
    assert!(l.centers_hz.windows(2).all(|w| w[1] > w[0]));
}

#[test]
fn indices_between_selects_bands_by_center() {
    let l = BandLayout::new(48_000);
    let bass = l.indices_between(30.0, 150.0);
    assert!(!bass.is_empty());
    for i in bass {
        assert!((30.0..150.0).contains(&l.centers_hz[i]));
    }
}

#[test]
fn sine_1khz_peaks_in_band_containing_1khz() {
    let g = Gen::new(SR);
    let frames = hops(SR, &g.sine(1000.0, 0.5, 0.5));
    let last = frames.last().unwrap();
    let (peak, _) =
        last.energies.iter().enumerate().fold(
            (0, 0.0f32),
            |acc, (i, &e)| if e > acc.1 { (i, e) } else { acc },
        );
    let c = BandLayout::new(SR).centers_hz[peak];
    assert!(
        (900.0..=1100.0).contains(&c),
        "centre de la bande pic = {c}"
    );
}

#[test]
fn one_second_yields_90_hops() {
    let g = Gen::new(SR);
    assert_eq!(hops(SR, &g.silence(1.0)).len(), 90);
}

#[test]
fn chunked_push_yields_same_hops() {
    let g = Gen::new(SR);
    let x = g.noise(1.0, 0.3, 3);
    let whole = hops(SR, &x);
    let mut a = SpectrumAnalyzer::new(SR);
    let mut parts = Vec::new();
    for c in x.chunks(441) {
        a.push(c, |r| parts.push(r.clone()));
    }
    assert_eq!(whole, parts);
}

#[test]
fn silence_gives_zero_energy_and_rms() {
    let g = Gen::new(SR);
    for r in hops(SR, &g.silence(0.2)) {
        assert_eq!(r.rms, 0.0);
        assert!(r.energies.iter().all(|&e| e == 0.0));
    }
}

#[test]
fn rms_of_full_scale_sine_is_about_0_707() {
    let g = Gen::new(SR);
    let r = hops(SR, &g.sine(440.0, 0.2, 1.0)).pop().unwrap();
    assert!(
        (r.rms - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.02,
        "rms = {}",
        r.rms
    );
}

#[test]
fn downmix_stereo_averages_channels() {
    let mut out = Vec::new();
    downmix_interleaved(&[1.0, 0.0, 0.5, 0.5], 2, &mut out);
    assert_eq!(out, vec![0.5, 0.5]);
}

#[test]
fn downmix_mono_is_identity() {
    let mut out = Vec::new();
    downmix_interleaved(&[0.1, 0.2], 1, &mut out);
    assert_eq!(out, vec![0.1, 0.2]);
}
