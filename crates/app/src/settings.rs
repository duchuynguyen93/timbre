//! Cài đặt lưu ở `settings.json`. File hỏng hay thiếu trường → dùng mặc định, không crash.

use std::path::Path;

use serde::{Deserialize, Serialize};
use timbre_dsp::{ChainParams, ClearMicParams, LatencyMode};

use crate::files;

/// Id preset mặc định khi mở lần đầu.
pub const DEFAULT_PRESET: &str = "natural";

/// Cài đặt của mic: không đổi khi chọn preset giọng.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MicSettings {
    pub input_gain_db: f32,
    pub denoise: bool,
    pub denoise_mix: f32,
    pub clear: ClearMicParams,
}

impl Default for MicSettings {
    fn default() -> Self {
        let d = ChainParams::default();
        Self {
            input_gain_db: d.input_gain_db,
            denoise: d.denoise,
            denoise_mix: d.denoise_mix,
            clear: d.clear,
        }
    }
}

impl MicSettings {
    /// Lấy phần mic của một bộ tham số đầy đủ.
    pub fn from_params(p: &ChainParams) -> Self {
        Self {
            input_gain_db: p.input_gain_db,
            denoise: p.denoise,
            denoise_mix: p.denoise_mix,
            clear: p.clear,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Tên thiết bị thu; `None` = mặc định hệ thống.
    pub input: Option<String>,
    /// Đầu ra mic ảo; `None` = tự chọn cáp ảo nếu thấy, không thì mặc định.
    pub output: Option<String>,
    /// Thiết bị nghe lại; `None` = mặc định hệ thống.
    pub monitor: Option<String>,
    pub monitor_enabled: bool,
    pub latency_mode: LatencyMode,
    /// Id preset đang chọn (dựng sẵn hoặc của người dùng).
    pub preset_id: String,
    /// Tham số giọng đang chỉnh (phần mic trong đây bị bỏ qua).
    pub voice: ChainParams,
    pub mic: MicSettings,
    /// Kích thước cửa sổ (px logic).
    pub window: Option<(f32, f32)>,
    /// Đã đóng banner "chưa có mic ảo" ở đầu cửa sổ.
    pub cable_banner_dismissed: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            input: None,
            output: None,
            monitor: None,
            monitor_enabled: false,
            latency_mode: LatencyMode::Balanced,
            preset_id: DEFAULT_PRESET.to_owned(),
            voice: ChainParams::default(),
            mic: MicSettings::default(),
            window: None,
            cable_banner_dismissed: false,
        }
    }
}

impl Settings {
    /// Kẹp mọi giá trị về phạm vi hợp lệ (file sửa tay có thể sai).
    pub fn sanitized(mut self) -> Self {
        self.voice = self.voice.clamped();
        let probe = ChainParams {
            input_gain_db: self.mic.input_gain_db,
            denoise: self.mic.denoise,
            denoise_mix: self.mic.denoise_mix,
            clear: self.mic.clear,
            ..ChainParams::default()
        }
        .clamped();
        self.mic = MicSettings {
            input_gain_db: probe.input_gain_db,
            denoise: probe.denoise,
            denoise_mix: probe.denoise_mix,
            clear: probe.clear,
        };
        self.window = self
            .window
            .filter(|(w, h)| w.is_finite() && h.is_finite() && *w >= 200.0 && *h >= 200.0);
        self
    }

    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str::<Self>(s).map(Self::sanitized)
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Đọc file; thiếu hoặc hỏng → mặc định (hỏng thì ghi log).
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::from_json(&text).unwrap_or_else(|e| {
                log::warn!("settings.json hỏng, dùng mặc định: {e}");
                Self::default()
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => {
                log::warn!("không đọc được settings.json: {e}");
                Self::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let json = self.to_json().map_err(std::io::Error::other)?;
        files::write_atomic(path, json.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("settings.json");
        let mut s = Settings {
            input: Some("Mic A".into()),
            latency_mode: LatencyMode::Low,
            ..Settings::default()
        };
        s.mic.clear.enabled = true;
        s.mic.clear.eq_gains_db[3] = 2.5;
        s.voice.pitch_semitones = 3.0;
        s.window = Some((1000.0, 700.0));
        s.save(&p).unwrap();
        assert_eq!(Settings::load(&p), s);
    }

    #[test]
    fn missing_file_gives_default() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            Settings::load(&dir.path().join("none.json")),
            Settings::default()
        );
    }

    #[test]
    fn corrupt_file_gives_default_without_panic() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("settings.json");
        std::fs::write(&p, "{ không phải json").unwrap();
        assert_eq!(Settings::load(&p), Settings::default());
    }

    #[test]
    fn partial_file_fills_defaults_and_clamps() {
        let s = Settings::from_json(
            r#"{"monitor_enabled": true, "voice": {"pitch_semitones": 99.0}, "mic": {"input_gain_db": -99.0}}"#,
        )
        .unwrap();
        assert!(s.monitor_enabled);
        assert_eq!(s.voice.pitch_semitones, 12.0);
        assert_eq!(s.mic.input_gain_db, -12.0);
        assert_eq!(s.preset_id, DEFAULT_PRESET);
        assert_eq!(s.latency_mode, LatencyMode::Balanced);
    }

    #[test]
    fn absurd_window_size_is_dropped() {
        let s = Settings::from_json(r#"{"window": [3.0, 5.0]}"#).unwrap();
        assert_eq!(s.window, None);
    }
}
