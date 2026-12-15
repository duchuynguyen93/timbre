//! Các núm trượt: ánh xạ slider ↔ trường của `ChainParams`, thang và cách hiển thị.

use timbre_dsp::ChainParams;

use crate::texts;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Knob {
    Pitch,
    Formant,
    Jitter,
    TremoloRate,
    TremoloDepth,
    Breath,
    RobotMix,
    RobotFreq,
    Drive,
    EqLow,
    EqMid,
    EqMidHz,
    EqHigh,
    ReverbMix,
    ReverbSize,
    Compress,
    OutputGain,
    // Cài đặt mic (không đổi theo preset).
    InputGain,
    DenoiseMix,
    ClearAmount,
    NasalCut,
    MudCut,
    Presence,
    Air,
}

pub const ALL: [Knob; 24] = [
    Knob::Pitch,
    Knob::Formant,
    Knob::Jitter,
    Knob::TremoloRate,
    Knob::TremoloDepth,
    Knob::Breath,
    Knob::RobotMix,
    Knob::RobotFreq,
    Knob::Drive,
    Knob::EqLow,
    Knob::EqMid,
    Knob::EqMidHz,
    Knob::EqHigh,
    Knob::ReverbMix,
    Knob::ReverbSize,
    Knob::Compress,
    Knob::OutputGain,
    Knob::InputGain,
    Knob::DenoiseMix,
    Knob::ClearAmount,
    Knob::NasalCut,
    Knob::MudCut,
    Knob::Presence,
    Knob::Air,
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Unit {
    Semitone,
    Percent,
    Db,
    Hz,
}

impl Knob {
    /// Núm thuộc cài đặt mic (không đổi khi chọn preset).
    pub fn is_mic(self) -> bool {
        matches!(
            self,
            Self::InputGain
                | Self::DenoiseMix
                | Self::ClearAmount
                | Self::NasalCut
                | Self::MudCut
                | Self::Presence
                | Self::Air
        )
    }

    /// (min, max, bước).
    pub fn range(self) -> (f32, f32, f32) {
        match self {
            Self::Pitch => (-12.0, 12.0, 0.5),
            Self::Formant => (-8.0, 8.0, 0.5),
            Self::TremoloRate => (2.0, 10.0, 0.1),
            Self::RobotFreq => (20.0, 200.0, 1.0),
            Self::EqLow | Self::EqMid | Self::EqHigh => (-12.0, 12.0, 0.5),
            Self::EqMidHz => (300.0, 4000.0, 10.0),
            Self::OutputGain => (-24.0, 12.0, 0.5),
            Self::InputGain => (-12.0, 24.0, 0.5),
            Self::NasalCut => (0.0, 12.0, 0.5),
            Self::MudCut => (0.0, 9.0, 0.5),
            Self::Presence | Self::Air => (-6.0, 9.0, 0.5),
            _ => (0.0, 1.0, 0.01),
        }
    }

    fn unit(self) -> Unit {
        match self {
            Self::Pitch | Self::Formant => Unit::Semitone,
            Self::TremoloRate | Self::RobotFreq | Self::EqMidHz => Unit::Hz,
            Self::EqLow
            | Self::EqMid
            | Self::EqHigh
            | Self::OutputGain
            | Self::InputGain
            | Self::NasalCut
            | Self::MudCut
            | Self::Presence
            | Self::Air => Unit::Db,
            _ => Unit::Percent,
        }
    }

    pub fn get(self, p: &ChainParams) -> f32 {
        match self {
            Self::Pitch => p.pitch_semitones,
            Self::Formant => p.formant_semitones,
            Self::Jitter => p.jitter,
            Self::TremoloRate => p.tremolo_rate_hz,
            Self::TremoloDepth => p.tremolo_depth,
            Self::Breath => p.breath,
            Self::RobotMix => p.robot_mix,
            Self::RobotFreq => p.robot_freq_hz,
            Self::Drive => p.drive,
            Self::EqLow => p.eq_low_db,
            Self::EqMid => p.eq_mid_db,
            Self::EqMidHz => p.eq_mid_hz,
            Self::EqHigh => p.eq_high_db,
            Self::ReverbMix => p.reverb_mix,
            Self::ReverbSize => p.reverb_size,
            Self::Compress => p.compress,
            Self::OutputGain => p.output_gain_db,
            Self::InputGain => p.input_gain_db,
            Self::DenoiseMix => p.denoise_mix,
            Self::ClearAmount => p.clear.amount,
            Self::NasalCut => p.clear.nasal_cut_db,
            Self::MudCut => p.clear.mud_cut_db,
            Self::Presence => p.clear.presence_db,
            Self::Air => p.clear.air_db,
        }
    }

    pub fn set(self, p: &mut ChainParams, v: f32) {
        match self {
            Self::Pitch => p.pitch_semitones = v,
            Self::Formant => p.formant_semitones = v,
            Self::Jitter => p.jitter = v,
            Self::TremoloRate => p.tremolo_rate_hz = v,
            Self::TremoloDepth => p.tremolo_depth = v,
            Self::Breath => p.breath = v,
            Self::RobotMix => p.robot_mix = v,
            Self::RobotFreq => p.robot_freq_hz = v,
            Self::Drive => p.drive = v,
            Self::EqLow => p.eq_low_db = v,
            Self::EqMid => p.eq_mid_db = v,
            Self::EqMidHz => p.eq_mid_hz = v,
            Self::EqHigh => p.eq_high_db = v,
            Self::ReverbMix => p.reverb_mix = v,
            Self::ReverbSize => p.reverb_size = v,
            Self::Compress => p.compress = v,
            Self::OutputGain => p.output_gain_db = v,
            Self::InputGain => p.input_gain_db = v,
            Self::DenoiseMix => p.denoise_mix = v,
            Self::ClearAmount => p.clear.amount = v,
            Self::NasalCut => p.clear.nasal_cut_db = v,
            Self::MudCut => p.clear.mud_cut_db = v,
            Self::Presence => p.clear.presence_db = v,
            Self::Air => p.clear.air_db = v,
        }
    }

    /// Giá trị kèm đơn vị để hiện cạnh nhãn.
    pub fn format(self, v: f32) -> String {
        match self.unit() {
            Unit::Semitone => format!("{v:+.1} {}", texts::unit_semitone()),
            Unit::Percent => format!("{:.0}%", v * 100.0),
            Unit::Db => format!("{v:+.1} dB"),
            Unit::Hz => format!("{v:.0} Hz"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_then_get_roundtrips_inside_range() {
        for k in ALL {
            let (lo, hi, _) = k.range();
            for v in [lo, (lo + hi) / 2.0, hi] {
                let mut p = ChainParams::default();
                k.set(&mut p, v);
                assert_eq!(k.get(&p), v, "{k:?}");
            }
        }
    }

    #[test]
    fn range_matches_dsp_clamp() {
        // Giới hạn của slider phải trùng giới hạn DSP kẹp, không thì giá trị hiện lệch giá trị thật.
        for k in ALL {
            let (lo, hi, _) = k.range();
            for v in [lo, hi] {
                let mut p = ChainParams::default();
                k.set(&mut p, v);
                assert_eq!(k.get(&p.clamped()), v, "{k:?} @ {v}");
            }
        }
    }

    #[test]
    fn mic_knobs_only_touch_mic_fields() {
        let base = ChainParams::default();
        for k in ALL.into_iter().filter(|k| k.is_mic()) {
            let mut p = base;
            k.set(&mut p, k.range().1);
            assert_eq!(
                crate::presets::voice_part(&p),
                crate::presets::voice_part(&base),
                "{k:?}"
            );
        }
    }
}
