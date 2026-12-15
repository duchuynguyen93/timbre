//! Cài đặt lưu ở `settings.json`. File hỏng hay thiếu trường → dùng mặc định, không crash.

use std::path::Path;

use serde::{Deserialize, Serialize};
use timbre_dsp::{ChainParams, ClearMicParams, DenoiseEngine, LatencyMode};
use timbre_platform::hotkey::{Chord, Key, Mods};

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

/// Ngôn ngữ giao diện do người dùng chọn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LangPref {
    Vi,
    En,
    /// Theo ngôn ngữ hệ thống (`vi*` → Tiếng Việt, khác → English). Phải đứng cuối cho `serde(other)`.
    #[default]
    #[serde(other)]
    Auto,
}

/// Chế độ màu giao diện do người dùng chọn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemePref {
    Light,
    Dark,
    /// Theo hệ thống. Phải đứng cuối cho `serde(other)`.
    #[default]
    #[serde(other)]
    System,
}

/// Số preset yêu thích tối đa (ứng với phím 1..9).
pub const MAX_FAVORITES: usize = 9;

/// Phím tắt toàn cục, lưu dạng chuỗi ("Ctrl+Alt+V"). Chuỗi rỗng = chưa gán.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeySettings {
    pub toggle_voice: String,
    pub toggle_bypass: String,
    /// Chỉ phím bổ trợ ("Ctrl+Alt"); số 1..9 đi kèm là preset yêu thích thứ n.
    pub favorite_mods: String,
    /// Dừng mọi clip soundboard (rỗng = chưa gán).
    pub stop_all: String,
}

impl Default for HotkeySettings {
    fn default() -> Self {
        Self {
            toggle_voice: "Ctrl+Alt+V".to_owned(),
            toggle_bypass: "Ctrl+Alt+B".to_owned(),
            favorite_mods: "Ctrl+Alt".to_owned(),
            stop_all: String::new(),
        }
    }
}

impl HotkeySettings {
    pub fn toggle_voice_chord(&self) -> Option<Chord> {
        Chord::parse(&self.toggle_voice)
    }

    pub fn toggle_bypass_chord(&self) -> Option<Chord> {
        Chord::parse(&self.toggle_bypass)
    }

    pub fn stop_all_chord(&self) -> Option<Chord> {
        Chord::parse(&self.stop_all)
    }

    /// Tổ hợp áp preset yêu thích thứ `n` (1..=9).
    pub fn favorite_chord(&self, n: u8) -> Option<Chord> {
        let mods = Mods::parse(&self.favorite_mods)?;
        Chord::new(mods, Key::Digit(n))
    }

    /// Chuỗi hỏng (sửa tay file) → mặc định của riêng mục đó; chuỗi rỗng giữ nguyên (đã gỡ).
    fn sanitized(mut self) -> Self {
        let d = Self::default();
        let voice_ok = Chord::parse(&self.toggle_voice).is_some();
        let bypass_ok = Chord::parse(&self.toggle_bypass).is_some();
        let mods_ok = Mods::parse(&self.favorite_mods)
            .and_then(|m| Chord::new(m, Key::Digit(1)))
            .is_some();
        if !self.toggle_voice.is_empty() && !voice_ok {
            self.toggle_voice = d.toggle_voice;
        }
        if !self.toggle_bypass.is_empty() && !bypass_ok {
            self.toggle_bypass = d.toggle_bypass;
        }
        if !self.favorite_mods.is_empty() && !mods_ok {
            self.favorite_mods = d.favorite_mods;
        }
        if Chord::parse(&self.stop_all).is_none() {
            self.stop_all.clear();
        }
        self
    }
}

/// Số clip soundboard tối đa.
pub const MAX_CLIPS: usize = 32;

/// Một clip soundboard: chỉ lưu đường dẫn gốc (không chép file), giải mã lại mỗi lần mở app.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipEntry {
    /// Định danh ổn định (không đổi khi xoá clip khác).
    pub id: u32,
    pub path: String,
    pub name: String,
    /// 0..=1.
    pub volume: f32,
    /// Chuỗi phím tắt ("Ctrl+Alt+F1"); rỗng = chưa gán.
    pub hotkey: String,
}

impl Default for ClipEntry {
    fn default() -> Self {
        Self {
            id: 0,
            path: String::new(),
            name: String::new(),
            volume: 0.8,
            hotkey: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundboardSettings {
    pub clips: Vec<ClipEntry>,
    /// Phát clip cả vào tai nghe của tôi (khi nghe lại đang tắt; đang bật thì đã nghe sẵn).
    pub to_headphones: bool,
}

impl SoundboardSettings {
    /// Cắt còn [`MAX_CLIPS`], kẹp âm lượng, id không trùng, phím hỏng thì để rỗng.
    fn sanitized(mut self) -> Self {
        self.clips.truncate(MAX_CLIPS);
        let mut used: Vec<u32> = Vec::new();
        let mut next = self.clips.iter().map(|c| c.id).max().map_or(1, |m| m + 1);
        for c in &mut self.clips {
            if used.contains(&c.id) {
                c.id = next;
                next += 1;
            }
            used.push(c.id);
            c.volume = if c.volume.is_finite() {
                c.volume.clamp(0.0, 1.0)
            } else {
                ClipEntry::default().volume
            };
            if Chord::parse(&c.hotkey).is_none() {
                c.hotkey.clear();
            }
        }
        self
    }

    /// Id chưa dùng cho clip mới.
    pub fn fresh_id(&self) -> u32 {
        self.clips.iter().map(|c| c.id).max().map_or(1, |m| m + 1)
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
    /// Nút X thoát hẳn thay vì ẩn xuống khay.
    pub close_to_exit: bool,
    /// Đã hiện lời báo "Timbre vẫn chạy ở khay" một lần.
    pub tray_hint_shown: bool,
    /// Mở app là tự bật đổi giọng nếu lần trước đang bật.
    pub auto_voice_on_start: bool,
    /// Lần trước người dùng để đổi giọng BẬT hay TẮT.
    pub last_voice_on: bool,
    pub hotkeys: HotkeySettings,
    /// Id preset yêu thích theo thứ tự thêm (tối đa [`MAX_FAVORITES`]).
    pub favorites: Vec<String>,
    pub language: LangPref,
    pub theme: ThemePref,
    /// Bộ lọc ồn của chuỗi: Nhẹ (RNNoise) hoặc Tốt (DeepFilterNet). Đổi = dựng lại chuỗi.
    pub denoise_engine: DenoiseEngine,
    pub soundboard: SoundboardSettings,
    /// Tự hỏi GitHub xem có bản mới không (lúc mở app, rồi mỗi 24 giờ).
    pub auto_update_check: bool,
    /// Bản đã bấm "Bỏ qua bản này" (không báo lại đúng bản đó).
    pub skipped_update: Option<String>,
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
            close_to_exit: false,
            tray_hint_shown: false,
            auto_voice_on_start: false,
            last_voice_on: false,
            hotkeys: HotkeySettings::default(),
            favorites: Vec::new(),
            language: LangPref::default(),
            theme: ThemePref::default(),
            denoise_engine: DenoiseEngine::default(),
            soundboard: SoundboardSettings::default(),
            auto_update_check: true,
            skipped_update: None,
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
        self.hotkeys = self.hotkeys.sanitized();
        self.soundboard = std::mem::take(&mut self.soundboard).sanitized();
        // Bỏ trùng, giữ thứ tự thêm, cắt còn 9.
        let mut seen = Vec::new();
        for id in std::mem::take(&mut self.favorites) {
            if !seen.contains(&id) && seen.len() < MAX_FAVORITES {
                seen.push(id);
            }
        }
        self.favorites = seen;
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
    fn hotkey_defaults_parse() {
        let h = HotkeySettings::default();
        assert_eq!(h.toggle_voice_chord().unwrap().to_string(), "Ctrl+Alt+V");
        assert_eq!(h.toggle_bypass_chord().unwrap().to_string(), "Ctrl+Alt+B");
        assert_eq!(h.favorite_chord(3).unwrap().to_string(), "Ctrl+Alt+3");
    }

    #[test]
    fn bad_hotkey_strings_fall_back_but_empty_stays_empty() {
        let s = Settings::from_json(
            r#"{"hotkeys": {"toggle_voice": "banana", "toggle_bypass": "", "favorite_mods": "V"}}"#,
        )
        .unwrap();
        assert_eq!(s.hotkeys.toggle_voice, "Ctrl+Alt+V");
        assert_eq!(s.hotkeys.toggle_bypass, "");
        assert_eq!(s.hotkeys.favorite_mods, "Ctrl+Alt");
        assert!(s.hotkeys.toggle_bypass_chord().is_none());
    }

    #[test]
    fn favorites_deduped_and_capped() {
        let ids: Vec<String> = (0..12).map(|i| format!("p{}", i % 11)).collect();
        let json = serde_json::json!({ "favorites": ids }).to_string();
        let s = Settings::from_json(&json).unwrap();
        assert_eq!(s.favorites.len(), MAX_FAVORITES);
        assert_eq!(s.favorites[0], "p0");
        let mut sorted = s.favorites.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), s.favorites.len());
    }

    #[test]
    fn new_fields_default_for_old_files() {
        let s = Settings::from_json(r#"{"monitor_enabled": true}"#).unwrap();
        assert!(!s.close_to_exit && !s.tray_hint_shown && !s.auto_voice_on_start);
        assert!(!s.last_voice_on);
        assert!(s.favorites.is_empty());
        assert_eq!(s.language, LangPref::Auto);
        assert_eq!(s.theme, ThemePref::System);
        assert!(s.auto_update_check);
        assert_eq!(s.skipped_update, None);
    }

    #[test]
    fn language_and_theme_roundtrip_and_bad_values_fall_back() {
        let s = Settings::from_json(r#"{"language": "en", "theme": "light"}"#).unwrap();
        assert_eq!((s.language, s.theme), (LangPref::En, ThemePref::Light));
        let json = s.to_json().unwrap();
        assert!(json.contains("\"language\": \"en\"") && json.contains("\"theme\": \"light\""));
        // Giá trị lạ (file sửa tay, bản sau) không làm mất cả file cài đặt.
        let odd = Settings::from_json(
            r#"{"language": "klingon", "theme": "neon", "monitor_enabled": true}"#,
        )
        .unwrap();
        assert_eq!(
            (odd.language, odd.theme),
            (LangPref::Auto, ThemePref::System)
        );
        assert!(odd.monitor_enabled);
    }

    #[test]
    fn denoise_engine_defaults_to_light_and_roundtrips() {
        let s = Settings::from_json("{}").unwrap();
        assert_eq!(s.denoise_engine, DenoiseEngine::Light);
        let s = Settings {
            denoise_engine: DenoiseEngine::Strong,
            ..Settings::default()
        };
        let back = Settings::from_json(&s.to_json().unwrap()).unwrap();
        assert_eq!(back.denoise_engine, DenoiseEngine::Strong);
    }

    #[test]
    fn soundboard_roundtrips_through_json() {
        let mut s = Settings::default();
        s.soundboard.to_headphones = true;
        s.soundboard.clips = vec![
            ClipEntry {
                id: 4,
                path: "C:\\sfx\\airhorn.mp3".into(),
                name: "Airhorn".into(),
                volume: 0.5,
                hotkey: "Ctrl+Alt+F1".into(),
            },
            ClipEntry {
                id: 9,
                path: "/home/a/clap.wav".into(),
                name: "Vỗ tay".into(),
                volume: 1.0,
                hotkey: String::new(),
            },
        ];
        let back = Settings::from_json(&s.to_json().unwrap()).unwrap();
        assert_eq!(back, s);
        assert_eq!(back.soundboard.fresh_id(), 10);
    }

    #[test]
    fn soundboard_is_sanitized() {
        let clips: Vec<serde_json::Value> = (0..40)
            .map(|i| serde_json::json!({"id": i % 3, "path": format!("/a/{i}.wav"), "volume": 7.0, "hotkey": "banana"}))
            .collect();
        let json = serde_json::json!({"soundboard": {"clips": clips}}).to_string();
        let s = Settings::from_json(&json).unwrap();
        assert_eq!(s.soundboard.clips.len(), MAX_CLIPS);
        let mut ids: Vec<u32> = s.soundboard.clips.iter().map(|c| c.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), MAX_CLIPS, "id phải duy nhất");
        assert!(
            s.soundboard
                .clips
                .iter()
                .all(|c| c.volume == 1.0 && c.hotkey.is_empty())
        );
        // Thiếu trường (file cũ / sửa tay) → mặc định.
        let old =
            Settings::from_json(r#"{"soundboard": {"clips": [{"path": "/x.wav"}]}}"#).unwrap();
        assert_eq!(old.soundboard.clips[0].volume, 0.8);
        assert!(!old.soundboard.to_headphones);
    }

    #[test]
    fn absurd_window_size_is_dropped() {
        let s = Settings::from_json(r#"{"window": [3.0, 5.0]}"#).unwrap();
        assert_eq!(s.window, None);
    }
}
