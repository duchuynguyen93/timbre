//! Tải, kiểm và giải nén gói VB-Audio Virtual Cable chính thức (Pack46), rồi chỉ cho người dùng bộ cài
//! gốc của VB-Audio trong Explorer.
//!
//! Timbre không tự chạy bộ cài và không nâng quyền: thư mục giải nén nằm trong %LOCALAPPDATA%, người
//! dùng ghi được, nên người dùng tự "Run as administrator". Timbre cũng không đóng gói VB-Cable.
//! Phần tải/kiểm/giải nén chạy được mọi hệ điều hành (test được trên macOS).

use std::fs::{self, File};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::download::{self, Limits, StreamError, to_hex};
use crate::paths;

/// Gói chính thức trên máy chủ VB-Audio.
pub const PACK_URL: &str = "https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip";
/// Kích thước đúng của gói (byte).
pub const PACK_SIZE: u64 = 1_324_680;
/// SHA-256 của gói, đã kiểm trước khi đưa vào code.
pub const PACK_SHA256: &str = "bc44e8974191a5a2427d6c979e2dab08dbb09925f3f435dfa2f0ba3e45b6eb90";
/// Trang tải của VB-Audio (dự phòng khi tự động thất bại).
pub const PACK_PAGE: &str = "https://vb-audio.com/Cable/";

/// Trần cứng khi tải: gói thật chỉ ~1.3 MB.
const MAX_DOWNLOAD: u64 = 8 * 1024 * 1024;
/// Trần tổng dung lượng giải nén (chống zip bomb).
const MAX_EXTRACTED: u64 = 32 * 1024 * 1024;
const PACK_ZIP: &str = "Pack46.zip";
const PACK_DIR: &str = "Pack46";

#[derive(Debug, thiserror::Error)]
pub enum CableError {
    #[error("lỗi mạng: {0}")]
    Network(String),
    #[error("file tải về lớn bất thường")]
    TooLarge,
    #[error("file tải về không khớp bản đã kiểm tra")]
    HashMismatch,
    #[error("lỗi đọc/ghi file: {0}")]
    Io(#[from] std::io::Error),
    #[error("file zip hỏng: {0}")]
    BadZip(String),
    #[error("không thấy bộ cài trong gói")]
    SetupMissing,
    #[error("đã huỷ")]
    Cancelled,
    #[error("hệ điều hành này chưa hỗ trợ")]
    Unsupported,
}

/// Tên bộ cài đúng kiến trúc: x64 cho x86_64 và aarch64 (Windows ARM chạy được x64), 32-bit còn lại.
pub fn setup_name() -> &'static str {
    if cfg!(any(target_arch = "x86_64", target_arch = "aarch64")) {
        "VBCABLE_Setup_x64.exe"
    } else {
        "VBCABLE_Setup.exe"
    }
}

/// Kiểm kích thước + SHA-256 của dữ liệu trong bộ nhớ.
pub fn verify_bytes(bytes: &[u8]) -> Result<(), CableError> {
    if bytes.len() as u64 != PACK_SIZE || to_hex(&Sha256::digest(bytes)) != PACK_SHA256 {
        return Err(CableError::HashMismatch);
    }
    Ok(())
}

/// Đọc gói đã tải vào RAM một lần (có trần) rồi kiểm trên chính buffer đó, để file trên đĩa bị tráo
/// sau khi kiểm cũng không ảnh hưởng. Sai thì xoá file và trả `HashMismatch`.
pub fn load_verified(path: &Path) -> Result<Vec<u8>, CableError> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_DOWNLOAD + 1)
        .read_to_end(&mut bytes)?;
    if let Err(e) = verify_bytes(&bytes) {
        let _ = fs::remove_file(path);
        return Err(e);
    }
    Ok(bytes)
}

/// Tải gói về `dest_zip` (qua file `*.part`, xong mới đổi tên). `progress(đã_tải, tổng)`; `cancel` bật
/// thì dừng và dọn file tạm.
pub fn download(
    dest_zip: &Path,
    progress: &dyn Fn(u64, u64),
    cancel: &AtomicBool,
) -> Result<(), CableError> {
    download_from(PACK_URL, dest_zip, progress, cancel)
}

fn download_from(
    url: &str,
    dest_zip: &Path,
    progress: &dyn Fn(u64, u64),
    cancel: &AtomicBool,
) -> Result<(), CableError> {
    let limits = Limits {
        max_bytes: MAX_DOWNLOAD,
        fallback_total: PACK_SIZE,
        global_timeout: Duration::from_secs(300),
    };
    download::download_to(url, dest_zip, limits, progress, cancel).map_err(CableError::from)
}

impl From<StreamError> for CableError {
    fn from(e: StreamError) -> Self {
        match e {
            StreamError::Network(m) => Self::Network(m),
            StreamError::TooLarge => Self::TooLarge,
            StreamError::Cancelled => Self::Cancelled,
            StreamError::Io(e) => Self::Io(e),
        }
    }
}

/// Giải nén ĐỦ mọi file vào `dir` (xoá thư mục cũ trước) rồi trả đường dẫn bộ cài đúng kiến trúc.
/// Bỏ entry có đường dẫn tuyệt đối hoặc chứa `..` (zip-slip).
pub fn extract(zip_bytes: &[u8], dir: &Path) -> Result<PathBuf, CableError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|e| CableError::BadZip(e.to_string()))?;
    if dir.exists() {
        fs::remove_dir_all(dir)?;
    }
    fs::create_dir_all(dir)?;

    let mut budget = MAX_EXTRACTED;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| CableError::BadZip(e.to_string()))?;
        if entry.is_dir() || entry.is_symlink() {
            continue;
        }
        let Some(rel) = entry.enclosed_name() else {
            log::warn!("bỏ entry zip #{i} có đường dẫn không an toàn");
            continue;
        };
        let target = dir.join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = File::create(&target)?;
        let copied = std::io::copy(&mut (&mut entry).take(budget + 1), &mut out)?;
        if copied > budget {
            return Err(CableError::TooLarge);
        }
        budget -= copied;
    }

    let setup = dir.join(setup_name());
    if setup.is_file() {
        Ok(setup)
    } else {
        Err(CableError::SetupMissing)
    }
}

/// Chuẩn bị bộ cài: dùng zip đã có nếu còn đúng, không thì tải; kiểm; giải nén. Trả đường dẫn bộ cài.
pub fn prepare(progress: &dyn Fn(u64, u64), cancel: &AtomicBool) -> Result<PathBuf, CableError> {
    let root = paths::local_data_dir().join("vbcable");
    let zip_path = root.join(PACK_ZIP);
    let cached = if zip_path.is_file() {
        load_verified(&zip_path).ok()
    } else {
        None
    };
    let bytes = if let Some(bytes) = cached {
        bytes
    } else {
        download(&zip_path, progress, cancel)?;
        load_verified(&zip_path)?
    };
    if cancel.load(Ordering::Relaxed) {
        return Err(CableError::Cancelled);
    }
    extract(&bytes, &root.join(PACK_DIR))
}

/// Mở Explorer với file bộ cài được chọn sẵn. Không chạy bộ cài, không chờ Explorer.
#[cfg(windows)]
pub fn reveal_setup(setup: &Path) -> Result<(), CableError> {
    use std::os::windows::process::CommandExt as _;

    let windir = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    // Explorer tự tách tham số, không theo quy tắc trích dẫn thông thường: phải đưa nguyên chuỗi.
    // Đường dẫn Windows không chứa được dấu `"`.
    std::process::Command::new(Path::new(&windir).join("explorer.exe"))
        .raw_arg(format!("/select,\"{}\"", setup.display()))
        .spawn()?;
    Ok(())
}

#[cfg(not(windows))]
pub fn reveal_setup(_setup: &Path) -> Result<(), CableError> {
    Err(CableError::Unsupported)
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    fn build_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        use zip::write::SimpleFileOptions;
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, data) in entries {
            w.start_file(*name, SimpleFileOptions::default()).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn verify_rejects_fake_bytes() {
        assert!(matches!(
            verify_bytes(b"gia mao"),
            Err(CableError::HashMismatch)
        ));
        // Đúng kích thước nhưng sai nội dung.
        let fake = vec![0u8; PACK_SIZE as usize];
        assert!(matches!(verify_bytes(&fake), Err(CableError::HashMismatch)));
    }

    #[test]
    fn load_mismatch_deletes_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.zip");
        fs::write(&p, vec![1u8; PACK_SIZE as usize]).unwrap();
        assert!(matches!(load_verified(&p), Err(CableError::HashMismatch)));
        assert!(!p.exists());
    }

    #[test]
    fn sha256_hex_is_correct() {
        // SHA-256("abc") chuẩn.
        assert_eq!(
            to_hex(&Sha256::digest(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn extract_all_files_and_return_setup() {
        let dir = tempfile::tempdir().unwrap();
        let zip = build_zip(&[
            (setup_name(), b"MZ"),
            ("vbaudio_cable64_win10.sys", b"sys"),
            ("vbMmeCable64_win10.inf", b"inf"),
            ("readme.txt", b"hi"),
        ]);
        let out = dir.path().join("out");
        // Thư mục cũ phải bị xoá sạch.
        fs::create_dir_all(&out).unwrap();
        fs::write(out.join("stale.txt"), b"old").unwrap();
        let setup = extract(&zip, &out).unwrap();
        assert_eq!(setup, out.join(setup_name()));
        for f in [
            "vbaudio_cable64_win10.sys",
            "vbMmeCable64_win10.inf",
            "readme.txt",
        ] {
            assert!(out.join(f).is_file(), "thiếu {f}");
        }
        assert!(!out.join("stale.txt").exists());
    }

    #[test]
    fn extract_ignores_zip_slip_entries() {
        let dir = tempfile::tempdir().unwrap();
        let abs = dir.path().join("abs_evil.txt");
        let abs_name = abs.to_string_lossy().into_owned();
        let zip = build_zip(&[
            (setup_name(), b"MZ"),
            ("../evil.txt", b"x"),
            ("sub/../../evil2.txt", b"x"),
            (abs_name.as_str(), b"x"),
        ]);
        let out = dir.path().join("work").join("out");
        extract(&zip, &out).unwrap();
        assert!(!dir.path().join("work").join("evil.txt").exists());
        assert!(!dir.path().join("work").join("evil2.txt").exists());
        assert!(!dir.path().join("evil.txt").exists());
        assert!(!abs.exists());
        // ZipWriter bỏ dấu "/" đầu entry tuyệt đối nên nó rơi vào trong `out`; điều cần chắc là
        // không có gì ghi ra ngoài `work`.
        let outside = fs::read_dir(dir.path().join("work")).unwrap().count();
        assert_eq!(outside, 1, "chỉ có thư mục out trong work");
    }

    #[test]
    fn extract_without_setup_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let zip = build_zip(&[("readme.txt", b"hi")]);
        assert!(matches!(
            extract(&zip, &dir.path().join("out")),
            Err(CableError::SetupMissing)
        ));
    }

    #[test]
    fn extract_bad_zip() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(
            extract(b"khong phai zip", &dir.path().join("out")),
            Err(CableError::BadZip(_))
        ));
    }

    #[test]
    fn download_cap_and_cancel() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;
        // Máy chủ cục bộ trả 9 MB không khai Content-Length (chunked) → vượt trần 8 MB.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for conn in listener.incoming().take(2) {
                let mut s = conn.unwrap();
                let mut req = [0u8; 1024];
                let _ = s.read(&mut req);
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n");
                let chunk = vec![7u8; 64 * 1024];
                for _ in 0..(9 * 1024 / 64) {
                    if s.write_all(&chunk).is_err() {
                        break;
                    }
                }
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("p.zip");
        let url = format!("http://127.0.0.1:{port}/p.zip");
        let no_cancel = AtomicBool::new(false);
        let r = download_from(&url, &dest, &|_, _| {}, &no_cancel);
        assert!(matches!(r, Err(CableError::TooLarge)), "{r:?}");
        assert!(!dest.exists());
        assert!(!dir.path().join("p.zip.part").exists());

        let cancel = AtomicBool::new(true);
        let r = download_from(&url, &dest, &|_, _| {}, &cancel);
        assert!(matches!(r, Err(CableError::Cancelled)), "{r:?}");
        assert!(!dir.path().join("p.zip.part").exists());
    }

    /// Tải thật từ VB-Audio rồi kiểm hash: `cargo test -p timbre-platform -- --ignored`.
    #[test]
    #[ignore = "cần mạng"]
    fn real_download_matches_pinned_hash() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("Pack46.zip");
        download(&dest, &|_, _| {}, &AtomicBool::new(false)).unwrap();
        let bytes = load_verified(&dest).unwrap();
        let setup = extract(&bytes, &dir.path().join("x")).unwrap();
        assert!(setup.is_file());
    }
}
