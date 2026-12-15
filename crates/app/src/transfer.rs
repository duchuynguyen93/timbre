//! Xuất/nhập preset ra file `.timbre.json`. Toàn bộ là hàm thuần trên văn bản/đường dẫn để test được;
//! app gọi chúng ở luồng nền (không đọc/ghi file trong `render`).
//!
//! File = `UserPreset` JSON + `format: "timbre-preset"` + `version: 1`.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use timbre_dsp::{ChainParams, UserPreset};

use crate::files;
use crate::presets::{self, UserStore};

pub const FORMAT: &str = "timbre-preset";
pub const VERSION: u32 = 1;
/// File lớn hơn mức này bị từ chối (preset thật chỉ vài KB).
pub const MAX_BYTES: u64 = 64 * 1024;
/// Đuôi file khi xuất.
pub const EXTENSION: &str = ".timbre.json";
/// Độ dài tên tối đa (khớp [`presets::clean_name`]).
const MAX_NAME: usize = 40;

#[derive(Debug, PartialEq, Eq)]
pub enum ImportError {
    TooLarge,
    Unreadable(String),
    /// Không phải JSON, hoặc `format` không phải `timbre-preset`.
    NotPreset,
    /// `version` mới hơn bản Timbre này hiểu.
    Unsupported(u32),
    /// Không có tên dùng được.
    Empty,
    /// Đọc được nhưng không ghi vào kho preset được.
    NotSaved(String),
}

#[derive(Serialize)]
struct FileOut<'a> {
    format: &'static str,
    version: u32,
    id: &'a str,
    name: &'a str,
    params: &'a ChainParams,
}

#[derive(Deserialize)]
struct FileIn {
    format: Option<String>,
    version: Option<u32>,
    name: Option<String>,
    #[serde(default)]
    params: ChainParams,
}

/// JSON để ghi ra file.
pub fn export_json(p: &UserPreset) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(&FileOut {
        format: FORMAT,
        version: VERSION,
        id: &p.id,
        name: &p.name,
        params: &p.params,
    })
}

/// Tên file gợi ý khi xuất.
pub fn suggested_file_name(preset_name: &str) -> String {
    format!("{}{EXTENSION}", presets::safe_stem(preset_name))
}

/// Bảo đảm đường dẫn người dùng chọn kết thúc bằng `.timbre.json`.
pub fn ensure_extension(path: PathBuf) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let lower = name.to_lowercase();
    if lower.ends_with(EXTENSION) {
        return path;
    }
    let stem = lower
        .strip_suffix(".json")
        .map(|_| &name[..name.len() - ".json".len()])
        .unwrap_or(&name);
    path.with_file_name(format!("{stem}{EXTENSION}"))
}

pub fn export_to(p: &UserPreset, path: &Path) -> std::io::Result<()> {
    let json = export_json(p).map_err(std::io::Error::other)?;
    files::write_atomic(path, json.as_bytes())
}

/// Đọc một preset từ văn bản. Chưa xét trùng tên (xem [`unique_name`]).
/// `params` được kẹp (`clamped`) rồi bỏ phần mic, giống preset nạp từ kho.
pub fn parse_import(text: &str) -> Result<(String, ChainParams), ImportError> {
    let f: FileIn = serde_json::from_str(text).map_err(|_err| ImportError::NotPreset)?;
    if f.format.as_deref() != Some(FORMAT) {
        return Err(ImportError::NotPreset);
    }
    match f.version {
        Some(v) if v > VERSION => return Err(ImportError::Unsupported(v)),
        Some(v) if v >= 1 => {}
        _ => return Err(ImportError::NotPreset),
    }
    let name = f
        .name
        .as_deref()
        .and_then(presets::clean_name)
        .ok_or(ImportError::Empty)?;
    Ok((name, presets::voice_part(&f.params.clamped())))
}

/// Đọc file, từ chối nếu quá [`MAX_BYTES`] (kể cả khi file lớn lên giữa chừng).
pub fn read_import_file(path: &Path) -> Result<(String, ChainParams), ImportError> {
    let unreadable = |e: std::io::Error| ImportError::Unreadable(e.to_string());
    let file = std::fs::File::open(path).map_err(unreadable)?;
    if file.metadata().map_err(unreadable)?.len() > MAX_BYTES {
        return Err(ImportError::TooLarge);
    }
    let mut buf = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(unreadable)?;
    if buf.len() as u64 > MAX_BYTES {
        return Err(ImportError::TooLarge);
    }
    let text = String::from_utf8(buf).map_err(|_err| ImportError::NotPreset)?;
    parse_import(&text)
}

/// Tên chưa trùng với `existing` (không phân biệt hoa thường): trùng thì thêm " (2)", " (3)"...
/// Cắt phần đầu để cả tên không quá 40 ký tự.
pub fn unique_name(name: &str, existing: &[String]) -> String {
    let taken = |cand: &str| {
        existing
            .iter()
            .any(|e| e.to_lowercase() == cand.to_lowercase())
    };
    if !taken(name) {
        return name.to_owned();
    }
    for n in 2.. {
        let suffix = format!(" ({n})");
        let keep = MAX_NAME.saturating_sub(suffix.chars().count());
        let base: String = name.chars().take(keep).collect();
        let cand = format!("{}{suffix}", base.trim_end());
        if !taken(&cand) {
            return cand;
        }
    }
    unreachable!("unbounded counter always finds a free name")
}

/// Kết quả nhập của một file.
pub struct Outcome {
    pub file: String,
    pub result: Result<UserPreset, ImportError>,
}

/// Nhập lần lượt từng file vào kho. Lỗi của file nào báo riêng file đó, không chặn file còn lại.
/// `existing` là các preset người dùng đang có (để tránh trùng tên và id).
pub fn import_files(paths: &[PathBuf], store: &UserStore, existing: &[UserPreset]) -> Vec<Outcome> {
    let mut names: Vec<String> = existing.iter().map(|p| p.name.clone()).collect();
    let mut ids: Vec<String> = existing.iter().map(|p| p.id.clone()).collect();
    paths
        .iter()
        .map(|path| {
            let file = path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let result = read_import_file(path).and_then(|(name, params)| {
                let name = unique_name(&name, &names);
                let id = store.fresh_id(&name, &ids);
                let preset = UserPreset {
                    id: id.clone(),
                    name: name.clone(),
                    params,
                };
                store
                    .save(&preset)
                    .map_err(|e| ImportError::NotSaved(e.to_string()))?;
                names.push(name);
                ids.push(id);
                Ok(preset)
            });
            Outcome { file, result }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> UserPreset {
        UserPreset {
            id: "user-giong thu".to_owned(),
            name: "Giọng thử".to_owned(),
            params: ChainParams {
                pitch_semitones: 3.5,
                reverb_mix: 0.25,
                ..ChainParams::default()
            },
        }
    }

    #[test]
    fn roundtrip_keeps_name_and_voice() {
        let json = export_json(&sample()).unwrap();
        assert!(json.contains("\"format\": \"timbre-preset\""));
        assert!(json.contains("\"version\": 1"));
        let (name, params) = parse_import(&json).unwrap();
        assert_eq!(name, "Giọng thử");
        assert_eq!(params, presets::voice_part(&sample().params));
    }

    #[test]
    fn rejects_wrong_format_and_garbage() {
        assert_eq!(parse_import("không phải json"), Err(ImportError::NotPreset));
        assert_eq!(parse_import("{}"), Err(ImportError::NotPreset));
        // preset thường của app (không có trường format) không phải file xuất.
        let plain = sample().to_json().unwrap();
        assert_eq!(parse_import(&plain), Err(ImportError::NotPreset));
        let other = export_json(&sample())
            .unwrap()
            .replace("timbre-preset", "khac");
        assert_eq!(parse_import(&other), Err(ImportError::NotPreset));
        let no_ver = r#"{"format":"timbre-preset","name":"a"}"#;
        assert_eq!(parse_import(no_ver), Err(ImportError::NotPreset));
    }

    #[test]
    fn newer_version_and_empty_name_are_rejected() {
        let v2 = export_json(&sample())
            .unwrap()
            .replace("\"version\": 1", "\"version\": 2");
        assert_eq!(parse_import(&v2), Err(ImportError::Unsupported(2)));
        let blank = r#"{"format":"timbre-preset","version":1,"name":"   "}"#;
        assert_eq!(parse_import(blank), Err(ImportError::Empty));
        let missing = r#"{"format":"timbre-preset","version":1}"#;
        assert_eq!(parse_import(missing), Err(ImportError::Empty));
    }

    #[test]
    fn params_are_clamped_and_mic_part_dropped() {
        let json = r#"{"format":"timbre-preset","version":1,"name":"x",
            "params":{"pitch_semitones":99.0,"denoise":true,"input_gain_db":9.0}}"#;
        let (_, p) = parse_import(json).unwrap();
        assert_eq!(p.pitch_semitones, 12.0);
        assert!(!p.denoise);
        assert_eq!(p.input_gain_db, ChainParams::default().input_gain_db);
    }

    #[test]
    fn unique_name_appends_counter_case_insensitively() {
        let have = vec!["Giọng A".to_owned(), "giọng a (2)".to_owned()];
        assert_eq!(unique_name("Mới", &have), "Mới");
        assert_eq!(unique_name("giọng a", &have), "giọng a (3)");
        let long = "x".repeat(40);
        let out = unique_name(&long, std::slice::from_ref(&long));
        assert_eq!(out.chars().count(), 40);
        assert!(out.ends_with(" (2)"));
    }

    #[test]
    fn extension_is_forced() {
        // So tên file và thư mục cha riêng: Windows ghép bằng `\`, Unix bằng `/`.
        let e = |s: &str| {
            let p = ensure_extension(PathBuf::from(s));
            assert_eq!(p.parent(), Some(std::path::Path::new("/tmp")));
            p.file_name().unwrap().to_string_lossy().into_owned()
        };
        assert_eq!(e("/tmp/a.timbre.json"), "a.timbre.json");
        assert_eq!(e("/tmp/a.TIMBRE.JSON"), "a.TIMBRE.JSON");
        assert_eq!(e("/tmp/a.json"), "a.timbre.json");
        assert_eq!(e("/tmp/a"), "a.timbre.json");
        assert_eq!(e("/tmp/a.txt"), "a.txt.timbre.json");
        assert_eq!(suggested_file_name("a/b"), "a_b.timbre.json");
    }

    #[test]
    fn oversized_file_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("big.timbre.json");
        std::fs::write(&p, vec![b' '; (MAX_BYTES + 1) as usize]).unwrap();
        assert_eq!(read_import_file(&p), Err(ImportError::TooLarge));
        let missing = dir.path().join("none.json");
        assert!(matches!(
            read_import_file(&missing),
            Err(ImportError::Unreadable(_))
        ));
    }

    #[test]
    fn batch_reports_each_file_and_dedupes_names() {
        let dir = tempfile::tempdir().unwrap();
        let store = UserStore::new(dir.path().join("presets"));
        let good = dir.path().join("a.timbre.json");
        export_to(&sample(), &good).unwrap();
        let bad = dir.path().join("bad.timbre.json");
        std::fs::write(&bad, "xx").unwrap();
        let big = dir.path().join("big.timbre.json");
        std::fs::write(&big, vec![b'x'; 70_000]).unwrap();

        let existing = vec![UserPreset {
            id: "user-Giọng thử".to_owned(),
            name: "Giọng thử".to_owned(),
            params: ChainParams::default(),
        }];
        // Nhập cùng file hai lần: lần hai phải ra tên "(3)" vì "(2)" đã dùng ở lần một.
        let paths = vec![good.clone(), bad, big, good];
        let out = import_files(&paths, &store, &existing);
        assert_eq!(out.len(), 4);
        assert_eq!(out[0].result.as_ref().unwrap().name, "Giọng thử (2)");
        assert_eq!(out[1].result.as_ref().unwrap_err(), &ImportError::NotPreset);
        assert_eq!(out[2].result.as_ref().unwrap_err(), &ImportError::TooLarge);
        assert_eq!(out[3].result.as_ref().unwrap().name, "Giọng thử (3)");
        assert_eq!(out[1].file, "bad.timbre.json");
        // Đã ghi vào kho thật, và đọc lại được.
        let saved = store.load_all();
        assert_eq!(saved.len(), 2);
        assert!(saved.iter().all(|p| p.params.pitch_semitones == 3.5));
    }
}
