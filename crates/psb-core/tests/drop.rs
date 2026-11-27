mod support;

use psb_core::{AnalysisSettings, DetectorState};
use support::{Gen, SR, assert_one_drop_near, concat, drops, gain_db, mix, run, run_with};

#[test]
fn classic_edm_structure_gives_one_drop_at_return() {
    assert_one_drop_near(&run(&Gen::new(SR).classic(), &[]), 28.0);
}

#[test]
fn silence_then_loud_start_is_not_a_drop() {
    let g = Gen::new(SR);
    let f = run(&concat(vec![g.silence(3.0), g.edm_drop(20.0)]), &[]);
    assert_eq!(drops(&f), Vec::<f32>::new());
}

#[test]
fn ad_break_is_not_a_drop() {
    let g = Gen::new(SR);
    let f = run(
        &concat(vec![g.edm_verse(20.0), g.silence(2.0), g.edm_drop(10.0)]),
        &[],
    );
    assert_eq!(drops(&f), Vec::<f32>::new());
}

#[test]
fn crossfade_with_track_change_signal_is_not_a_drop() {
    let g = Gen::new(SR);
    let x = concat(vec![
        g.edm_verse(15.0),
        g.edm_breakdown(10.0),
        g.edm_drop(15.0),
    ]);
    assert_eq!(drops(&run(&x, &[25.0])), Vec::<f32>::new());
}

#[test]
fn same_audio_without_track_change_signal_drops() {
    // Témoin du test précédent : c'est bien le signal qui empêche le drop.
    let g = Gen::new(SR);
    let x = concat(vec![
        g.edm_verse(15.0),
        g.edm_breakdown(10.0),
        g.edm_drop(15.0),
    ]);
    assert_one_drop_near(&run(&x, &[]), 25.0);
}

#[test]
fn cooldown_suppresses_second_drop() {
    let g = Gen::new(SR);
    let x = concat(vec![
        g.edm_verse(20.0),
        g.edm_breakdown(4.0),
        g.edm_drop(2.0),
        g.edm_breakdown(4.0),
        g.edm_drop(10.0),
    ]);
    assert_one_drop_near(&run(&x, &[]), 24.0);
}

#[test]
fn breakdown_times_out_after_30s() {
    let g = Gen::new(SR);
    let x = concat(vec![
        g.edm_verse(20.0),
        g.edm_breakdown(35.0),
        g.edm_drop(10.0),
    ]);
    assert_eq!(drops(&run(&x, &[])), Vec::<f32>::new());
}

#[test]
fn stronger_return_gives_higher_intensity() {
    let g = Gen::new(SR);
    let intensity = |db: f32| {
        let mut d = g.edm_drop(10.0);
        gain_db(&mut d, db);
        let f = run(
            &concat(vec![g.edm_verse(20.0), g.edm_breakdown(8.0), d]),
            &[],
        );
        let ev: Vec<f32> = f
            .iter()
            .filter_map(|f| f.drop.map(|d| d.intensity))
            .collect();
        assert_eq!(ev.len(), 1, "gain {db} dB : {ev:?}");
        ev[0]
    };
    let (a, b) = (intensity(0.0), intensity(6.0));
    assert!((0.0..=1.0).contains(&a) && (0.0..=1.0).contains(&b));
    assert!(b > a, "+0 dB : {a}, +6 dB : {b}");
}

#[test]
fn state_sequence_is_observable() {
    let f = run(&Gen::new(SR).classic(), &[]);
    let mut seq: Vec<DetectorState> = Vec::new();
    for fr in &f {
        if seq.last() != Some(&fr.state) {
            seq.push(fr.state);
        }
    }
    use DetectorState::*;
    let expected = [WarmUp, Normal, Breakdown, Cooldown];
    let mut it = seq.iter();
    for s in expected {
        assert!(
            it.any(|x| *x == s),
            "séquence {seq:?} sans {s:?} dans l'ordre"
        );
    }
}

#[test]
fn long_silence_is_reported() {
    let g = Gen::new(SR);
    let f = run(&concat(vec![g.edm_verse(8.0), g.silence(3.0)]), &[]);
    assert_eq!(f.last().unwrap().state, DetectorState::Silence);
}

// Review Focus 3
#[test]
fn quiet_music_still_drops() {
    let mut x = Gen::new(SR).classic();
    gain_db(&mut x, -35.0);
    assert_one_drop_near(&run(&x, &[]), 28.0);
}

// Review Focus 5
#[test]
fn content_without_bass_never_drops() {
    let g = Gen::new(SR);
    let x: Vec<f32> = g
        .band_noise(60.0, 300.0, 3000.0, 0.3, 13)
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            let t = i as f32 / SR as f32;
            s * (0.5 + 0.5 * (std::f32::consts::TAU * 2.0 * t).sin())
        })
        .collect();
    let f = run(&x, &[]);
    assert_eq!(drops(&f), Vec::<f32>::new());
    assert!(
        f.iter().all(|fr| fr.state != DetectorState::Breakdown),
        "Breakdown sans basses"
    );
}

/// Revue finale : une voix masculine (fondamentale dans 30–150 Hz) ne doit déclencher aucun drop.
#[test]
fn male_voice_never_drops() {
    for (f0, seed) in [
        (85.0, 4),
        (100.0, 5),
        (125.0, 3),
        (140.0, 6),
        (160.0, 9),
        (180.0, 7),
    ] {
        let f = run(&support::voice(SR, 240.0, f0, seed), &[]);
        assert_eq!(drops(&f), Vec::<f32>::new(), "f0 = {f0} Hz");
    }
}

#[test]
fn short_gap_before_drop_still_drops() {
    // Coupure de 0,8 s juste avant le drop (effet de production courant).
    let g = Gen::new(SR);
    let x = concat(vec![
        g.edm_verse(20.0),
        g.edm_breakdown(8.0),
        g.silence(0.8),
        g.edm_drop(10.0),
    ]);
    assert_one_drop_near(&run(&x, &[]), 28.8);
}

#[test]
fn energy_ratio_is_neutral_on_steady_music_after_reset() {
    use psb_core::{BeatDetector, DropDetector, HOP, SpectrumAnalyzer};
    let hop_secs = HOP as f32 / SR as f32;
    let mut spec = SpectrumAnalyzer::new(SR);
    let layout = spec.layout().clone();
    let mut beat = BeatDetector::new(hop_secs);
    let mut drop = DropDetector::new(hop_secs);
    drop.on_track_changed();
    let mut ratio_at_6s = None;
    let mut hop = 0usize;
    spec.push(&Gen::new(SR).edm_verse(10.0), |raw| {
        let b = beat.process(raw, &layout, 2.0);
        drop.process(0, raw, &layout, &b, 1.46);
        hop += 1;
        if hop == (6.0 / hop_secs) as usize {
            ratio_at_6s = Some(drop.energy_ratio());
        }
    });
    let r = ratio_at_6s.unwrap();
    assert!((0.8..=1.25).contains(&r), "E_s/E_l à 6 s = {r}");
}

// Calage J2b : scénarios tirés des traces réelles (note de calage).

#[test]
fn short_bass_cut_before_drop_still_drops() {
    // Basses coupées 1,5 s seulement avant le drop (cf. « Flying Temple », « Take Me »).
    let g = Gen::new(SR);
    let x = concat(vec![
        g.edm_verse(20.0),
        g.edm_breakdown(1.5),
        g.edm_drop(10.0),
    ]);
    assert_one_drop_near(&run(&x, &[]), 21.5);
}

#[test]
fn kick_only_build_is_not_the_drop() {
    // Montée rythmée par des kicks seuls (cf. « Lost Utopia ») : les basses retombent
    // entre les coups, ce n'est pas le drop ; le drop est l'arrivée de la basse soutenue.
    let g = Gen::new(SR);
    let build = support::mix(&[
        &g.kicks(128.0, 10.0, 0.7),
        &g.band_noise(10.0, 300.0, 2000.0, 0.2, 11),
        &g.band_noise(10.0, 6000.0, 12000.0, 0.05, 7),
    ]);
    let x = concat(vec![
        g.edm_verse(20.0),
        g.edm_breakdown(8.0),
        build,
        g.edm_drop(10.0),
    ]);
    assert_one_drop_near(&run(&x, &[]), 38.0);
}

#[test]
fn much_stronger_drop_overrides_cooldown() {
    // Retour faible pris pour un drop, puis vrai drop 4 s plus tard (cf. « Flying Temple ») :
    // une nouvelle coupure des basses réarme pour un drop nettement plus fort.
    let g = Gen::new(SR);
    // Première partie 9 dB plus bas : le retour faible dépasse bien les basses du couplet,
    // le vrai drop est nettement plus fort.
    let mut first = concat(vec![
        g.edm_verse(20.0),
        g.edm_breakdown(4.0),
        g.edm_drop(4.0),
        g.edm_breakdown(1.5),
    ]);
    gain_db(&mut first, -9.0);
    let x = concat(vec![first, g.edm_drop(10.0)]);
    let d = drops(&run(&x, &[]));
    assert_eq!(d.len(), 2, "{d:?}");
    assert!((d[0] - 24.0).abs() <= 1.0, "{d:?}");
    assert!((d[1] - 29.5).abs() <= 1.0, "{d:?}");
}

#[test]
fn rearm_in_cooldown_does_not_outlast_the_cooldown() {
    // Coupure brève des basses pendant le Cooldown (réarmement exigeant), puis vrai
    // breakdown et drop ordinaire 14 s après le premier : il doit être détecté.
    let g = Gen::new(SR);
    let x = concat(vec![
        g.edm_verse(20.0),
        g.edm_breakdown(4.0),
        g.edm_drop(6.0),
        g.edm_breakdown(1.5),
        g.edm_verse(2.5),
        g.edm_breakdown(4.0),
        g.edm_drop(10.0),
    ]);
    let d = drops(&run(&x, &[]));
    assert_eq!(d.len(), 2, "{d:?}");
    assert!((d[0] - 24.0).abs() <= 1.0, "{d:?}");
    assert!((d[1] - 38.0).abs() <= 1.0, "{d:?}");
}

/// Le curseur « Sensibilité » ne règle que les beats affichés : la confirmation d'un drop
/// utilise un beat de référence fixe (revue J4 : faux drops sur « Loop » au-delà de 0,5).
#[test]
fn drops_do_not_depend_on_sensitivity() {
    let g = Gen::new(SR);
    let mut soft_drop = g.edm_drop(10.0);
    gain_db(&mut soft_drop, -14.0);
    let x = concat(vec![
        g.edm_verse(20.0),
        g.edm_breakdown(8.0),
        soft_drop,
        g.edm_breakdown(6.0),
        g.edm_drop(8.0),
    ]);
    let at = |sensitivity: f32| {
        drops(&run_with(
            SR,
            &x,
            &[],
            AnalysisSettings {
                sensitivity,
                ..Default::default()
            },
        ))
    };
    let reference = at(0.5);
    for s in [0.0f32, 0.2, 0.8, 1.0] {
        assert_eq!(at(s), reference, "sensibilité {s}");
    }
}

#[test]
fn reference_onset_ignores_k() {
    let g = Gen::new(SR);
    let mut kicks = g.kicks(128.0, 6.0, 0.6);
    gain_db(&mut kicks, -18.0);
    let x = mix(&[&kicks, &g.sine(55.0, 6.0, 0.3)]);
    let refs = |k: f32| {
        let mut spec = psb_core::SpectrumAnalyzer::new(SR);
        let layout = spec.layout().clone();
        let mut beat = psb_core::BeatDetector::new(psb_core::HOP as f32 / SR as f32);
        let mut out = Vec::new();
        spec.push(&x, |raw| out.push(beat.process(raw, &layout, k).onset_ref));
        out
    };
    assert_eq!(refs(1.0), refs(3.0));
}

/// Retard (ms) entre le début daté de chaque drop et la trame qui l'émet.
fn emission_delays_ms(frames: &[psb_core::AnalysisFrame]) -> Vec<u64> {
    frames
        .iter()
        .filter_map(|f| f.drop.map(|d| f.t_ms - d.t_ms))
        .collect()
}

#[test]
fn strong_drop_is_emitted_quickly() {
    // Retour des basses très au-dessus du seuil (couplet calme, drop plein) : l'effet
    // visuel part sans attendre la confirmation complète (retour de l'auteur, J4).
    let g = Gen::new(SR);
    let mut verse = g.edm_verse(20.0);
    gain_db(&mut verse, -12.0);
    let f = run(
        &concat(vec![verse, g.edm_breakdown(8.0), g.edm_drop(10.0)]),
        &[],
    );
    assert_one_drop_near(&f, 28.0);
    let d = emission_delays_ms(&f);
    assert!(d[0] <= 150, "émis {} ms après le retour", d[0]);
}

#[test]
fn ordinary_drop_keeps_full_confirmation() {
    // Garde-fou : un retour proche du seuil attend toujours la confirmation complète
    // (sinon les montées en kicks seuls deviennent des drops).
    let f = run(&Gen::new(SR).classic(), &[]);
    let d = emission_delays_ms(&f);
    assert_eq!(d.len(), 1);
    assert!(d[0] >= 250, "émis {} ms après le retour", d[0]);
}
