//! Tham số của chuỗi xử lý: Copy, không cấp phát, serde-friendly.

use serde::{Deserialize, Serialize};

/// Nguồn băng thông cho Clear Mic.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BandSource {
    /// Tự dò: min(rate/2·0.95, cutoff dò được).
    #[default]
    Auto,
    /// Mic băng hẹp (CVSD, ~4 kHz).
    Narrow4k,
    /// Mic băng rộng vừa (mSBC, ~8 kHz).
    Wide8k,
    /// Băng đầy đủ, không bandwidth extension.
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClearMicParams {
    pub enabled: bool,
    pub source: BandSource,
    /// Mức bandwidth extension 0..1.
    pub amount: f32,
    /// Cắt cộng hưởng mũi ~1 kHz, 0..12 dB.
    pub nasal_cut_db: f32,
    /// Cắt bùn ~300 Hz, 0..9 dB.
    pub mud_cut_db: f32,
    pub presence_db: f32,
    pub air_db: f32,
    /// EQ 7 băng octave 125,250,500,1k,2k,4k,8k (±6 dB), thường do hiệu chỉnh điền.
    pub eq_gains_db: [f32; 7],
}

impl Default for ClearMicParams {
    fn default() -> Self {
        Self {
            enabled: false,
            source: BandSource::Auto,
            amount: 0.8,
            nasal_cut_db: 4.0,
            mud_cut_db: 2.0,
            presence_db: 2.0,
            air_db: 2.0,
            eq_gains_db: [0.0; 7],
        }
    }
}

impl ClearMicParams {
    pub fn clamped(mut self) -> Self {
        self.amount = self.amount.clamp(0.0, 1.0);
        self.nasal_cut_db = self.nasal_cut_db.clamp(0.0, 12.0);
        self.mud_cut_db = self.mud_cut_db.clamp(0.0, 9.0);
        self.presence_db = self.presence_db.clamp(-6.0, 9.0);
        self.air_db = self.air_db.clamp(-6.0, 9.0);
        for g in &mut self.eq_gains_db {
            *g = g.clamp(-6.0, 6.0);
        }
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChainParams {
    pub input_gain_db: f32,
    pub denoise: bool,
    pub denoise_mix: f32,
    pub clear: ClearMicParams,
    pub pitch_semitones: f32,
    pub formant_semitones: f32,
    pub jitter: f32,
    pub tremolo_rate_hz: f32,
    pub tremolo_depth: f32,
    pub breath: f32,
    pub robot_mix: f32,
    pub robot_freq_hz: f32,
    pub drive: f32,
    pub walkie: bool,
    pub eq_low_db: f32,
    pub eq_mid_db: f32,
    pub eq_mid_hz: f32,
    pub eq_high_db: f32,
    pub reverb_mix: f32,
    pub reverb_size: f32,
    pub compress: f32,
    pub output_gain_db: f32,
}

impl Default for ChainParams {
    /// Giọng gốc, Clear Mic tắt.
    fn default() -> Self {
        Self {
            input_gain_db: 0.0,
            denoise: false,
            denoise_mix: 1.0,
            clear: ClearMicParams::default(),
            pitch_semitones: 0.0,
            formant_semitones: 0.0,
            jitter: 0.0,
            tremolo_rate_hz: 5.0,
            tremolo_depth: 0.0,
            breath: 0.0,
            robot_mix: 0.0,
            robot_freq_hz: 80.0,
            drive: 0.0,
            walkie: false,
            eq_low_db: 0.0,
            eq_mid_db: 0.0,
            eq_mid_hz: 1500.0,
            eq_high_db: 0.0,
            reverb_mix: 0.0,
            reverb_size: 0.5,
            compress: 0.0,
            output_gain_db: 0.0,
        }
    }
}

fn finite_or(x: f32, d: f32) -> f32 {
    if x.is_finite() { x } else { d }
}

impl ChainParams {
    /// Kẹp mọi trường vào phạm vi hợp lệ (NaN/inf về giá trị mặc định).
    pub fn clamped(self) -> Self {
        let d = Self::default();
        let mut p = self;
        p.input_gain_db = finite_or(p.input_gain_db, d.input_gain_db).clamp(-12.0, 24.0);
        p.denoise_mix = finite_or(p.denoise_mix, d.denoise_mix).clamp(0.0, 1.0);
        p.clear.amount = finite_or(p.clear.amount, 0.0);
        p.clear.nasal_cut_db = finite_or(p.clear.nasal_cut_db, 0.0);
        p.clear.mud_cut_db = finite_or(p.clear.mud_cut_db, 0.0);
        p.clear.presence_db = finite_or(p.clear.presence_db, 0.0);
        p.clear.air_db = finite_or(p.clear.air_db, 0.0);
        for g in &mut p.clear.eq_gains_db {
            *g = finite_or(*g, 0.0);
        }
        p.clear = p.clear.clamped();
        p.pitch_semitones = finite_or(p.pitch_semitones, 0.0).clamp(-12.0, 12.0);
        p.formant_semitones = finite_or(p.formant_semitones, 0.0).clamp(-8.0, 8.0);
        p.jitter = finite_or(p.jitter, 0.0).clamp(0.0, 1.0);
        p.tremolo_rate_hz = finite_or(p.tremolo_rate_hz, d.tremolo_rate_hz).clamp(2.0, 10.0);
        p.tremolo_depth = finite_or(p.tremolo_depth, 0.0).clamp(0.0, 1.0);
        p.breath = finite_or(p.breath, 0.0).clamp(0.0, 1.0);
        p.robot_mix = finite_or(p.robot_mix, 0.0).clamp(0.0, 1.0);
        p.robot_freq_hz = finite_or(p.robot_freq_hz, d.robot_freq_hz).clamp(20.0, 200.0);
        p.drive = finite_or(p.drive, 0.0).clamp(0.0, 1.0);
        p.eq_low_db = finite_or(p.eq_low_db, 0.0).clamp(-12.0, 12.0);
        p.eq_mid_db = finite_or(p.eq_mid_db, 0.0).clamp(-12.0, 12.0);
        p.eq_mid_hz = finite_or(p.eq_mid_hz, d.eq_mid_hz).clamp(300.0, 4000.0);
        p.eq_high_db = finite_or(p.eq_high_db, 0.0).clamp(-12.0, 12.0);
        p.reverb_mix = finite_or(p.reverb_mix, 0.0).clamp(0.0, 1.0);
        p.reverb_size = finite_or(p.reverb_size, d.reverb_size).clamp(0.0, 1.0);
        p.compress = finite_or(p.compress, 0.0).clamp(0.0, 1.0);
        p.output_gain_db = finite_or(p.output_gain_db, 0.0).clamp(-24.0, 12.0);
        p
    }
}

/// Chế độ độ trễ → cấu hình Signalsmith Stretch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LatencyMode {
    Low,
    #[default]
    Balanced,
    Quality,
}

/// Bộ lọc ồn của chuỗi; chọn lúc dựng chain vì độ trễ khác nhau.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DenoiseEngine {
    /// RNNoise (nnnoiseless): nhẹ, trễ 20 ms.
    #[default]
    Light,
    /// DeepFilterNet 3: sạch hơn, tốn CPU hơn, chạy trên luồng nền, trễ lớn hơn.
    Strong,
}
