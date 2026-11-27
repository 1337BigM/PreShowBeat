use psb_core::{
    AnalysisPatch, AnalysisSettings, Settings, SettingsPatch, VisualPatch, VisualSettings,
    is_hex_color,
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
            effect_intensity: 0.8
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
