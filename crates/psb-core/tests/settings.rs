use psb_core::{
    AnalysisPatch, AnalysisSettings, IdleMode, Layout, Settings, SettingsPatch, VisualPatch,
    VisualSettings, clean_text, is_hex_color,
};

#[test]
fn default_settings_match_spec_colors() {
    let s = Settings::default();
    assert_eq!(s.analysis, AnalysisSettings::default());
    assert_eq!(
        s.visual,
        VisualSettings {
            primary_color: "#00E5FF".into(),
            secondary_color: "#FF2BD6".into(),
            effect_intensity: 0.8,
            layout: Layout::Circle,
            title_text: "Starting Soon".into(),
            end_text: "On y va !".into(),
            countdown_secs: 120,
            idle_mode: IdleMode::Ambient,
            logo_rev: 0,
        }
    );
}

#[test]
fn settings_roundtrip_in_json() {
    let s = Settings::default();
    let json = serde_json::to_string(&s).unwrap();
    assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), s);
}

#[test]
fn missing_fields_take_defaults() {
    let s: Settings = serde_json::from_str(r##"{"visual":{"primary_color":"#112233"}}"##).unwrap();
    assert_eq!(s.analysis, AnalysisSettings::default());
    assert_eq!(s.visual.primary_color, "#112233");
    assert_eq!(s.visual.secondary_color, "#FF2BD6");
    assert_eq!(s.visual.effect_intensity, 0.8);
}

#[test]
fn unknown_fields_are_ignored() {
    let s: Settings =
        serde_json::from_str(r#"{"analysis":{"sensitivity":0.7,"futur":1},"autre":true}"#).unwrap();
    assert_eq!(s.analysis.sensitivity, 0.7);
}

#[test]
fn hex_colors_are_recognized() {
    assert!(is_hex_color("#00e5ff"));
    assert!(is_hex_color("#FF2BD6"));
    for ko in ["red", "#12345", "#1234567", "00E5FF", "#GG0000", ""] {
        assert!(!is_hex_color(ko), "{ko}");
    }
}

#[test]
fn validated_clamps_and_repairs() {
    let mut s = Settings::default();
    s.analysis.sensitivity = 7.0;
    s.visual.effect_intensity = f32::NAN;
    s.visual.primary_color = "red".into();
    s.visual.secondary_color = "#123456".into();
    let v = s.validated();
    assert_eq!(v.analysis.sensitivity, 1.0);
    assert_eq!(v.visual.effect_intensity, 0.8);
    assert_eq!(v.visual.primary_color, "#00E5FF");
    assert_eq!(v.visual.secondary_color, "#123456");
    let mut s = Settings::default();
    s.visual.effect_intensity = -2.0;
    assert_eq!(s.validated().visual.effect_intensity, 0.0);
}

#[test]
fn patch_changes_only_given_fields() {
    let base = Settings::default();
    let patch = SettingsPatch {
        analysis: Some(AnalysisPatch {
            drop_threshold: Some(0.6),
            ..Default::default()
        }),
        visual: None,
    };
    let mut expected = base.clone();
    expected.analysis.drop_threshold = 0.6;
    assert_eq!(base.apply(&patch), expected);
    // Le correctif se lit aussi depuis le JSON de l'UI.
    let p: SettingsPatch = serde_json::from_str(r#"{"visual":{"effect_intensity":0.3}}"#).unwrap();
    assert_eq!(base.apply(&p).visual.effect_intensity, 0.3);
    assert_eq!(base.apply(&p).analysis, base.analysis);
}

#[test]
fn invalid_color_in_patch_keeps_previous() {
    let mut base = Settings::default();
    base.visual.primary_color = "#123456".into();
    let patch = SettingsPatch {
        analysis: None,
        visual: Some(VisualPatch {
            primary_color: Some("bleu".into()),
            effect_intensity: Some(5.0),
            ..Default::default()
        }),
    };
    let out = base.apply(&patch);
    assert_eq!(out.visual.primary_color, "#123456");
    assert_eq!(out.visual.effect_intensity, 1.0);
}

// --- J4 : réglages du thème « Pulse » ---

#[test]
fn j3_file_gets_j4_defaults() {
    let s: Settings = serde_json::from_str(r##"{"visual":{"primary_color":"#112233"}}"##).unwrap();
    let v = s.validated().visual;
    assert_eq!(v.primary_color, "#112233");
    assert_eq!(v.layout, Layout::Circle);
    assert_eq!(v.title_text, "Starting Soon");
    assert_eq!(v.end_text, "On y va !");
    assert_eq!(v.countdown_secs, 120);
    assert_eq!(v.idle_mode, IdleMode::Ambient);
    assert_eq!(v.logo_rev, 0);
}

#[test]
fn unknown_layout_and_idle_fall_back() {
    let s: Settings = serde_json::from_str(
        r##"{"visual":{"layout":"spirale","idle_mode":"x","title_text":"Bientôt","countdown_secs":300}}"##,
    )
    .unwrap();
    assert_eq!(s.visual.layout, Layout::Circle);
    assert_eq!(s.visual.idle_mode, IdleMode::Ambient);
    assert_eq!(s.visual.title_text, "Bientôt");
    assert_eq!(s.visual.countdown_secs, 300);
    let b: Settings =
        serde_json::from_str(r##"{"visual":{"layout":"bottom","idle_mode":"transparent"}}"##)
            .unwrap();
    assert_eq!(b.visual.layout, Layout::Bottom);
    assert_eq!(b.visual.idle_mode, IdleMode::Transparent);
}

#[test]
fn clean_text_truncates_by_chars() {
    assert_eq!(clean_text(&"é".repeat(70), 60).chars().count(), 60);
    let notes = clean_text(&"🎵".repeat(50), 40);
    assert_eq!(notes, "🎵".repeat(40));
}

#[test]
fn clean_text_replaces_controls_and_trims() {
    assert_eq!(
        clean_text(
            "  Live
soon	 ",
            60
        ),
        "Live soon"
    );
}

fn visual_patch(v: VisualPatch) -> SettingsPatch {
    SettingsPatch {
        visual: Some(v),
        ..SettingsPatch::default()
    }
}

#[test]
fn empty_title_is_kept_empty() {
    let s = Settings::default().apply(&visual_patch(VisualPatch {
        title_text: Some(String::new()),
        ..VisualPatch::default()
    }));
    assert_eq!(s.visual.title_text, "");
}

#[test]
fn long_title_in_patch_is_truncated() {
    let s = Settings::default().apply(&visual_patch(VisualPatch {
        title_text: Some("x".repeat(100)),
        end_text: Some("y".repeat(100)),
        ..VisualPatch::default()
    }));
    assert_eq!(s.visual.title_text.chars().count(), 60);
    assert_eq!(s.visual.end_text.chars().count(), 40);
}

#[test]
fn countdown_is_clamped() {
    let low = Settings::default().apply(&visual_patch(VisualPatch {
        countdown_secs: Some(3),
        ..VisualPatch::default()
    }));
    assert_eq!(low.visual.countdown_secs, 10);
    let high = Settings::default().apply(&visual_patch(VisualPatch {
        countdown_secs: Some(99_999),
        ..VisualPatch::default()
    }));
    assert_eq!(high.visual.countdown_secs, 3600);
}

#[test]
fn patch_sets_layout_and_idle_mode() {
    let s = Settings::default().apply(&visual_patch(VisualPatch {
        layout: Some(Layout::Bottom),
        idle_mode: Some(IdleMode::Transparent),
        ..VisualPatch::default()
    }));
    assert_eq!(s.visual.layout, Layout::Bottom);
    assert_eq!(s.visual.idle_mode, IdleMode::Transparent);
}

#[test]
fn patch_cannot_set_logo_rev() {
    let patch: SettingsPatch = serde_json::from_str(r#"{"visual":{"logo_rev":5}}"#).unwrap();
    assert_eq!(Settings::default().apply(&patch).visual.logo_rev, 0);
}

#[test]
fn with_logo_rev_sets_only_rev() {
    let s = Settings::default();
    let r = s.with_logo_rev(3);
    assert_eq!(r.visual.logo_rev, 3);
    assert_eq!(r.with_logo_rev(0), s);
}
