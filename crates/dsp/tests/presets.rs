use std::collections::HashSet;
use timbre_dsp::*;

#[test]
fn builtin_presets_are_complete_and_valid() {
    let p = builtin_presets();
    assert_eq!(p.len(), 19);
    let ids: HashSet<_> = p.iter().map(|x| x.id.as_str()).collect();
    assert_eq!(ids.len(), 19, "id trùng");
    for want in [
        "natural",
        "male_deep",
        "male_young",
        "female",
        "female_low",
        "girl",
        "boy",
        "old_man",
        "old_woman",
        "high",
        "low",
        "night_storyteller",
        "radio_host",
        "commentator",
        "robot",
        "monster",
        "chipmunk",
        "walkie",
        "cave",
    ] {
        assert!(ids.contains(want), "thiếu {want}");
    }
    for x in &p {
        assert_eq!(x.params, x.params.clamped(), "{} ngoài phạm vi", x.id);
        assert!(!x.params.clear.enabled, "{}: Clear Mic phải tắt", x.id);
        assert!(!x.name.is_empty());
        let json = serde_json::to_string(x).unwrap();
        let back: Preset = serde_json::from_str(&json).unwrap();
        assert_eq!(&back, x, "{} khứ hồi", x.id);
    }
}

#[test]
fn user_preset_round_trip_and_defaults() {
    let u = UserPreset {
        id: "mine".into(),
        name: "Của tôi".into(),
        params: ChainParams {
            pitch_semitones: 3.0,
            ..Default::default()
        },
    };
    let back = UserPreset::from_json(&u.to_json().unwrap()).unwrap();
    assert_eq!(back, u);

    // JSON thiếu trường vẫn đọc được, trường ngoài phạm vi bị kẹp.
    let partial = UserPreset::from_json(
        r#"{"id":"a","name":"b","params":{"pitch_semitones":99.0,"clear":{"enabled":true}}}"#,
    )
    .unwrap();
    assert_eq!(partial.params.pitch_semitones, 12.0);
    assert!(partial.params.clear.enabled);
    assert_eq!(partial.params.reverb_mix, 0.0);
    let empty = UserPreset::from_json(r#"{"id":"a","name":"b"}"#).unwrap();
    assert_eq!(empty.params, ChainParams::default());
}

#[test]
fn clamped_pulls_everything_into_range() {
    let wild = ChainParams {
        input_gain_db: 1e9,
        pitch_semitones: f32::NAN,
        formant_semitones: -99.0,
        tremolo_rate_hz: 0.0,
        eq_mid_hz: 1.0,
        output_gain_db: -1e9,
        ..Default::default()
    }
    .clamped();
    assert_eq!(wild.input_gain_db, 24.0);
    assert_eq!(wild.pitch_semitones, 0.0);
    assert_eq!(wild.formant_semitones, -8.0);
    assert_eq!(wild.tremolo_rate_hz, 2.0);
    assert_eq!(wild.eq_mid_hz, 300.0);
    assert_eq!(wild.output_gain_db, -24.0);
}
