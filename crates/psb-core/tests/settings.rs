use psb_core::{AnalysisSettings, Settings, VisualSettings};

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
