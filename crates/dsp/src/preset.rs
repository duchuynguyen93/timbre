//! Preset dựng sẵn và preset người dùng.
//!
//! Clear Mic, lọc ồn và gain vào là cài đặt riêng của mic nên preset để mặc định
//! (tắt); app ghép chúng vào khi áp preset.

use crate::params::ChainParams;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PresetGroup {
    Basic,
    Style,
    Effect,
    User,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub group: PresetGroup,
    pub params: ChainParams,
}

/// Preset người dùng lưu thành JSON.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UserPreset {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub params: ChainParams,
}

impl UserPreset {
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        let mut p: Self = serde_json::from_str(s)?;
        p.params = p.params.clamped();
        Ok(p)
    }

    pub fn into_preset(self) -> Preset {
        Preset {
            id: self.id,
            name: self.name,
            group: PresetGroup::User,
            params: self.params,
        }
    }
}

fn preset(id: &str, name: &str, group: PresetGroup, params: ChainParams) -> Preset {
    Preset {
        id: id.to_owned(),
        name: name.to_owned(),
        group,
        params: params.clamped(),
    }
}

/// 19 preset dựng sẵn theo plan.
pub fn builtin_presets() -> Vec<Preset> {
    use PresetGroup::{Basic, Effect, Style};
    let d = ChainParams::default;
    vec![
        preset("natural", "Giọng gốc", Basic, d()),
        preset(
            "male_deep",
            "Nam trầm",
            Basic,
            ChainParams {
                pitch_semitones: -4.0,
                formant_semitones: -2.0,
                eq_low_db: 3.0,
                compress: 0.2,
                ..d()
            },
        ),
        preset(
            "male_young",
            "Nam trẻ",
            Basic,
            ChainParams {
                pitch_semitones: 2.0,
                formant_semitones: 1.0,
                eq_mid_db: 2.5,
                eq_mid_hz: 3000.0,
                compress: 0.2,
                ..d()
            },
        ),
        preset(
            "female",
            "Nữ",
            Basic,
            ChainParams {
                pitch_semitones: 6.0,
                formant_semitones: 2.5,
                eq_low_db: -2.0,
                eq_high_db: 1.5,
                compress: 0.2,
                ..d()
            },
        ),
        preset(
            "female_low",
            "Nữ trầm",
            Basic,
            ChainParams {
                pitch_semitones: 4.0,
                formant_semitones: 2.0,
                eq_low_db: -1.0,
                eq_high_db: 1.0,
                compress: 0.2,
                ..d()
            },
        ),
        preset(
            "girl",
            "Bé gái",
            Basic,
            ChainParams {
                pitch_semitones: 8.0,
                formant_semitones: 3.5,
                eq_low_db: -4.0,
                eq_high_db: 2.5,
                ..d()
            },
        ),
        preset(
            "boy",
            "Bé trai",
            Basic,
            ChainParams {
                pitch_semitones: 5.0,
                formant_semitones: 4.0,
                eq_low_db: -3.0,
                eq_high_db: 2.0,
                ..d()
            },
        ),
        preset(
            "old_man",
            "Cụ ông",
            Basic,
            ChainParams {
                pitch_semitones: -2.0,
                jitter: 0.5,
                tremolo_rate_hz: 5.5,
                tremolo_depth: 0.2,
                breath: 0.35,
                eq_high_db: -4.0,
                ..d()
            },
        ),
        preset(
            "old_woman",
            "Cụ bà",
            Basic,
            ChainParams {
                pitch_semitones: 4.0,
                formant_semitones: 1.5,
                jitter: 0.55,
                tremolo_rate_hz: 6.0,
                tremolo_depth: 0.2,
                breath: 0.3,
                eq_high_db: -3.0,
                ..d()
            },
        ),
        preset(
            "high",
            "Cao vút",
            Basic,
            ChainParams {
                pitch_semitones: 9.0,
                formant_semitones: 1.5,
                eq_low_db: -3.0,
                eq_high_db: 1.5,
                ..d()
            },
        ),
        preset(
            "low",
            "Trầm đục",
            Basic,
            ChainParams {
                pitch_semitones: -7.0,
                formant_semitones: -3.0,
                eq_low_db: 3.0,
                eq_high_db: -3.0,
                ..d()
            },
        ),
        preset(
            "night_storyteller",
            "Kể chuyện đêm khuya",
            Style,
            ChainParams {
                pitch_semitones: -1.5,
                formant_semitones: -0.5,
                breath: 0.12,
                eq_low_db: 3.5,
                eq_high_db: -2.5,
                compress: 0.6,
                reverb_mix: 0.12,
                reverb_size: 0.25,
                output_gain_db: 1.0,
                ..d()
            },
        ),
        preset(
            "radio_host",
            "Phát thanh viên",
            Style,
            ChainParams {
                pitch_semitones: -1.0,
                eq_low_db: 3.0,
                eq_mid_db: 3.0,
                eq_mid_hz: 3000.0,
                eq_high_db: 1.0,
                compress: 0.8,
                output_gain_db: 1.0,
                ..d()
            },
        ),
        preset(
            "commentator",
            "Bình luận viên",
            Style,
            ChainParams {
                pitch_semitones: 0.5,
                eq_mid_db: 2.0,
                eq_mid_hz: 2500.0,
                eq_high_db: 3.0,
                drive: 0.12,
                compress: 0.65,
                ..d()
            },
        ),
        preset(
            "robot",
            "Robot",
            Effect,
            ChainParams {
                robot_mix: 0.9,
                robot_freq_hz: 60.0,
                eq_mid_db: 3.0,
                eq_mid_hz: 1800.0,
                reverb_mix: 0.3,
                reverb_size: 0.2,
                compress: 0.4,
                ..d()
            },
        ),
        preset(
            "monster",
            "Quái vật",
            Effect,
            ChainParams {
                pitch_semitones: -12.0,
                formant_semitones: -5.0,
                drive: 0.45,
                eq_low_db: 4.0,
                eq_high_db: -4.0,
                reverb_mix: 0.25,
                reverb_size: 0.6,
                compress: 0.4,
                ..d()
            },
        ),
        preset(
            "chipmunk",
            "Sóc chuột",
            Effect,
            ChainParams {
                pitch_semitones: 12.0,
                formant_semitones: 6.0,
                eq_low_db: -5.0,
                eq_high_db: 2.0,
                ..d()
            },
        ),
        preset(
            "walkie",
            "Bộ đàm",
            Effect,
            ChainParams {
                walkie: true,
                drive: 0.1,
                compress: 0.6,
                ..d()
            },
        ),
        preset(
            "cave",
            "Trong hang",
            Effect,
            ChainParams {
                reverb_mix: 0.65,
                reverb_size: 0.95,
                eq_high_db: -2.0,
                ..d()
            },
        ),
    ]
}
