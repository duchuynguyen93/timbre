//! Preset: ghép giọng + mic, so với preset gốc, và kho preset người dùng (`presets/*.json`).

use std::path::PathBuf;

use timbre_dsp::{ChainParams, Preset, UserPreset, builtin_presets};

use crate::files;
use crate::settings::MicSettings;

/// Tiền tố id của preset người dùng (tránh trùng id dựng sẵn).
pub const USER_ID_PREFIX: &str = "user-";

/// Giữ phần giọng của `p`; phần mic (gain vào, lọc ồn, Clear Mic) về mặc định.
pub fn voice_part(p: &ChainParams) -> ChainParams {
    let d = ChainParams::default();
    ChainParams {
        input_gain_db: d.input_gain_db,
        denoise: d.denoise,
        denoise_mix: d.denoise_mix,
        clear: d.clear,
        ..*p
    }
}

/// Tham số thực gửi xuống chuỗi: giọng từ preset/chỉnh tay + mic riêng.
pub fn merge(voice: &ChainParams, mic: &MicSettings) -> ChainParams {
    ChainParams {
        input_gain_db: mic.input_gain_db,
        denoise: mic.denoise,
        denoise_mix: mic.denoise_mix,
        clear: mic.clear,
        ..*voice
    }
    .clamped()
}

/// Phần giọng đã khác preset gốc chưa.
pub fn is_modified(current: &ChainParams, base: &ChainParams) -> bool {
    voice_part(current) != voice_part(base)
}

/// Tên file an toàn trên Windows/macOS từ tên người dùng gõ. Không bao giờ rỗng.
pub fn safe_stem(name: &str) -> String {
    const RESERVED: [&str; 22] = [
        "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
        "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
    ];
    let mut s: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else if c.is_whitespace() {
                ' '
            } else {
                c
            }
        })
        .collect();
    s = s.trim().trim_matches('.').trim().to_owned();
    // Cắt theo ký tự, tối đa 60.
    s = s.chars().take(60).collect::<String>().trim_end().to_owned();
    if s.is_empty() {
        s = "preset".to_owned();
    }
    if RESERVED.contains(&s.to_lowercase().as_str()) {
        s.push('_');
    }
    s
}

/// Tên hiển thị hợp lệ: bỏ khoảng trắng thừa, không rỗng, tối đa 40 ký tự.
pub fn clean_name(name: &str) -> Option<String> {
    let n: String = name
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(40)
        .collect();
    let n = n.trim().to_owned();
    (!n.is_empty()).then_some(n)
}

/// Kho preset người dùng: mỗi preset một file JSON.
#[derive(Clone)]
pub struct UserStore {
    dir: PathBuf,
}

impl UserStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn path(&self, id: &str) -> PathBuf {
        self.dir
            .join(format!("{}.json", id.trim_start_matches(USER_ID_PREFIX)))
    }

    /// Đọc mọi preset; file hỏng bị bỏ qua (có log). Sắp theo tên.
    pub fn load_all(&self) -> Vec<UserPreset> {
        let Ok(rd) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut out: Vec<UserPreset> = rd
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .filter_map(
                |p| match std::fs::read_to_string(&p).map(|t| UserPreset::from_json(&t)) {
                    Ok(Ok(mut up)) => {
                        // Id luôn theo tên file để đổi tên/xoá không lệch.
                        let stem = p.file_stem()?.to_string_lossy().into_owned();
                        up.id = format!("{USER_ID_PREFIX}{stem}");
                        up.params = voice_part(&up.params);
                        Some(up)
                    }
                    Ok(Err(e)) => {
                        log::warn!("bỏ qua preset hỏng {}: {e}", p.display());
                        None
                    }
                    Err(e) => {
                        log::warn!("không đọc được {}: {e}", p.display());
                        None
                    }
                },
            )
            .collect();
        out.sort_by_key(|p| p.name.to_lowercase());
        out
    }

    /// Một id chưa dùng, dựa trên tên.
    pub fn fresh_id(&self, name: &str, taken: &[String]) -> String {
        let stem = safe_stem(name);
        let mut n = 1;
        loop {
            let cand = if n == 1 {
                stem.clone()
            } else {
                format!("{stem} ({n})")
            };
            let id = format!("{USER_ID_PREFIX}{cand}");
            if !taken.contains(&id) && !self.path(&id).exists() {
                return id;
            }
            n += 1;
        }
    }

    pub fn save(&self, preset: &UserPreset) -> std::io::Result<()> {
        let json = preset.to_json().map_err(std::io::Error::other)?;
        files::write_atomic(&self.path(&preset.id), json.as_bytes())
    }

    pub fn delete(&self, id: &str) -> std::io::Result<()> {
        match std::fs::remove_file(self.path(id)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// Mọi preset: dựng sẵn rồi của người dùng.
pub fn all_presets(user: &[UserPreset]) -> Vec<Preset> {
    let mut v = builtin_presets();
    v.extend(user.iter().cloned().map(UserPreset::into_preset));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_keeps_mic_settings_regardless_of_preset() {
        let mut mic = MicSettings {
            input_gain_db: 6.0,
            denoise: true,
            ..MicSettings::default()
        };
        mic.clear.enabled = true;
        for p in builtin_presets() {
            let m = merge(&p.params, &mic);
            assert_eq!(m.input_gain_db, 6.0, "{}", p.id);
            assert!(m.denoise && m.clear.enabled, "{}", p.id);
            assert_eq!(m.pitch_semitones, p.params.pitch_semitones);
        }
    }

    #[test]
    fn voice_part_ignores_mic_fields() {
        let a = ChainParams {
            pitch_semitones: 2.0,
            ..ChainParams::default()
        };
        let mut b = a;
        b.denoise = true;
        b.clear.enabled = true;
        b.input_gain_db = 5.0;
        assert!(!is_modified(&b, &a));
        b.reverb_mix = 0.3;
        assert!(is_modified(&b, &a));
    }

    #[test]
    fn safe_stem_handles_bad_names() {
        assert_eq!(safe_stem("Giọng kể chuyện"), "Giọng kể chuyện");
        assert_eq!(safe_stem("a/b\\c:d*e?"), "a_b_c_d_e_");
        assert_eq!(safe_stem("   "), "preset");
        assert_eq!(safe_stem("..."), "preset");
        assert_eq!(safe_stem("CON"), "CON_");
        assert_eq!(safe_stem("nul"), "nul_");
        assert_eq!(safe_stem("tên.").as_str(), "tên");
        assert_eq!(safe_stem(&"x".repeat(200)).chars().count(), 60);
    }

    #[test]
    fn clean_name_trims_and_rejects_empty() {
        assert_eq!(clean_name("  hai   chữ "), Some("hai chữ".into()));
        assert_eq!(clean_name("   "), None);
        assert_eq!(clean_name(&"y".repeat(100)).unwrap().chars().count(), 40);
    }

    #[test]
    fn store_save_load_rename_delete() {
        let dir = tempfile::tempdir().unwrap();
        let store = UserStore::new(dir.path().join("presets"));
        assert!(store.load_all().is_empty());

        let id = store.fresh_id("Giọng thử", &[]);
        // `denoise` là phần mic, phải bị bỏ khi nạp lại.
        let params = ChainParams {
            pitch_semitones: 4.0,
            denoise: true,
            ..ChainParams::default()
        };
        let mut up = UserPreset {
            id: id.clone(),
            name: "Giọng thử".into(),
            params,
        };
        store.save(&up).unwrap();
        // Trùng tên → id khác.
        let id2 = store.fresh_id("Giọng thử", &[]);
        assert_ne!(id, id2);

        let loaded = store.load_all();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, id);
        assert_eq!(loaded[0].params.pitch_semitones, 4.0);
        assert!(!loaded[0].params.denoise);

        up.name = "Tên mới".into();
        store.save(&up).unwrap();
        assert_eq!(store.load_all()[0].name, "Tên mới");

        store.delete(&id).unwrap();
        assert!(store.load_all().is_empty());
        store.delete(&id).unwrap(); // xoá lần hai không lỗi
    }

    #[test]
    fn corrupt_preset_file_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let store = UserStore::new(dir.path().to_path_buf());
        std::fs::write(dir.path().join("hong.json"), "xxx").unwrap();
        std::fs::write(dir.path().join("ghi-chu.txt"), "bỏ qua").unwrap();
        assert!(store.load_all().is_empty());
    }
}
