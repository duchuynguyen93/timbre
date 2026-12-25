//! Cập nhật Timbre qua GitHub Releases.
//!
//! [`check_latest`] chỉ hỏi (một GET), không tải gì. [`download_installer`] và [`launch_installer`]
//! chỉ chạy khi người dùng bấm "Cập nhật": tải bộ cài của release, kiểm SHA-256 do GitHub công bố
//! (`digest` của asset), rồi mở nó (không cần quyền admin, bộ cài là per-user). Mọi hàm chạy ở luồng
//! nền của app; [`check_latest`] chặn tối đa [`TIMEOUT`].

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use crate::download::{self, Limits, StreamError};
use crate::paths;

const LATEST_URL: &str = "https://api.github.com/repos/duchuynguyen93/timbre/releases/latest";
/// Trang release dự phòng khi GitHub không trả `html_url` hợp lệ.
pub const RELEASES_PAGE: &str = "https://github.com/duchuynguyen93/timbre/releases/latest";
pub const TIMEOUT: Duration = Duration::from_secs(10);
/// Link tải hợp lệ của asset phải bắt đầu bằng tiền tố này.
const DOWNLOAD_PREFIX: &str = "https://github.com/duchuynguyen93/timbre/releases/download/";
/// Bộ cài lớn hơn mức này (byte) bị từ chối.
pub const MAX_INSTALLER: u64 = 100 * 1024 * 1024;
/// Thời gian tối đa cho cả lần tải bộ cài.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// Trả lời của GitHub nhỏ (vài KB); chặn trên để không đọc bừa.
const MAX_BODY: u64 = 512 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Bản "x.y.z" (đã bỏ tiền tố `v`).
    pub version: String,
    /// Trang release để mở bằng trình duyệt.
    pub url: String,
    /// Bộ cài tải được và kiểm được; `None` thì UI quay về mở trang tải.
    pub installer: Option<Installer>,
}

/// Bộ cài `Timbre-{version}-setup.exe` của một release, đủ thông tin để tải và kiểm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installer {
    /// `browser_download_url` của asset (đã kiểm thuộc repo Timbre).
    pub url: String,
    /// Dung lượng (byte), 1..=[`MAX_INSTALLER`].
    pub size: u64,
    /// SHA-256 hex thường (64 ký tự) do GitHub công bố.
    pub sha256: String,
}

impl Installer {
    /// Tên file (đoạn cuối của link; đã kiểm bằng `Timbre-{version}-setup.exe`).
    pub fn file_name(&self) -> &str {
        self.url.rsplit('/').next().unwrap_or("Timbre-setup.exe")
    }
}

/// Bản Timbre đang chạy đến từ đâu; quyết định nút "Cập nhật" làm gì.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallKind {
    /// Cài bằng bộ cài Inno Setup: chạy bộ cài mới là cập nhật đúng chỗ.
    Installed,
    /// Bản giải nén từ zip: chạy bộ cài sẽ đẻ thêm một bản cài, nên chỉ mở trang tải.
    Portable,
}

/// Bộ cài Inno đặt trình gỡ `unins000.exe` cạnh exe; bản portable không có. Không biết exe ở đâu thì
/// coi là portable (chỉ mở trang tải, không chạy gì).
pub fn install_kind(exe: Option<&Path>, is_file: impl Fn(&Path) -> bool) -> InstallKind {
    match exe.and_then(Path::parent) {
        Some(dir) if is_file(&dir.join("unins000.exe")) => InstallKind::Installed,
        _ => InstallKind::Portable,
    }
}

/// [`install_kind`] của tiến trình đang chạy.
pub fn current_install_kind() -> InstallKind {
    install_kind(std::env::current_exe().ok().as_deref(), Path::is_file)
}

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("lỗi mạng: {0}")]
    Network(String),
    #[error("trả lời không đọc được: {0}")]
    Parse(String),
    #[error("file tải về lớn bất thường")]
    TooLarge,
    #[error("file tải về không khớp mã SHA-256 của bản phát hành")]
    HashMismatch,
    #[error("lỗi đọc/ghi file: {0}")]
    Io(#[from] std::io::Error),
    #[error("đã huỷ")]
    Cancelled,
    #[error("hệ điều hành này chưa hỗ trợ cập nhật tự động")]
    Unsupported,
}

impl From<StreamError> for UpdateError {
    fn from(e: StreamError) -> Self {
        match e {
            StreamError::Network(m) => Self::Network(m),
            StreamError::TooLarge => Self::TooLarge,
            StreamError::Cancelled => Self::Cancelled,
            StreamError::Io(e) => Self::Io(e),
        }
    }
}

/// "v1.2.3" hoặc "1.2.3" → (1, 2, 3). Bản có hậu tố tiền phát hành ("1.2.3-beta.1") hoặc thiếu phần
/// → `None`. Metadata build ("+abc") bị bỏ qua.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim();
    let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
    let s = s.split('+').next()?;
    if s.contains('-') {
        return None;
    }
    let mut parts = s.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    parts.next().is_none().then_some((major, minor, patch))
}

/// `candidate` là bản ổn định và mới hơn `current`. Bản không đọc được thì coi như không mới.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(c), Some(cur)) => c > cur,
        _ => false,
    }
}

/// Đọc JSON của `releases/latest`. `None` nếu là bản nháp / tiền phát hành / tag không phải x.y.z.
pub fn parse_latest(json: &str) -> Result<Option<Release>, UpdateError> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| UpdateError::Parse(e.to_string()))?;
    let flag = |k: &str| {
        v.get(k)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
    };
    if flag("draft") || flag("prerelease") {
        return Ok(None);
    }
    let tag = v
        .get("tag_name")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| UpdateError::Parse("thiếu tag_name".to_owned()))?;
    let Some((major, minor, patch)) = parse_version(tag) else {
        return Ok(None);
    };
    // Chỉ mở link thật của GitHub; còn lại dùng trang release mặc định.
    let url = v
        .get("html_url")
        .and_then(serde_json::Value::as_str)
        .filter(|u| u.starts_with("https://github.com/duchuynguyen93/timbre/"))
        .unwrap_or(RELEASES_PAGE);
    let version = format!("{major}.{minor}.{patch}");
    let installer = parse_installer(&v, &version);
    Ok(Some(Release {
        version,
        url: url.to_owned(),
        installer,
    }))
}

/// `digest` dạng "sha256:<64 hex>" → hex thường. Khác đi thì `None`.
fn parse_digest(digest: &str) -> Option<String> {
    let hex = digest.strip_prefix("sha256:")?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| hex.to_ascii_lowercase())
}

/// Tìm asset `Timbre-{version}-setup.exe` và kiểm tên, link, dung lượng, digest. Thiếu hoặc sai bất kỳ
/// phần nào → `None` (không đoán).
fn parse_installer(release: &serde_json::Value, version: &str) -> Option<Installer> {
    let want = format!("Timbre-{version}-setup.exe");
    let asset = release
        .get("assets")?
        .as_array()?
        .iter()
        .find(|a| a.get("name").and_then(serde_json::Value::as_str) == Some(want.as_str()))?;
    let url = asset
        .get("browser_download_url")?
        .as_str()
        .filter(|u| u.starts_with(DOWNLOAD_PREFIX) && u.ends_with(&format!("/{want}")))?;
    let size = asset
        .get("size")?
        .as_u64()
        .filter(|s| (1..=MAX_INSTALLER).contains(s))?;
    let sha256 = parse_digest(asset.get("digest")?.as_str()?)?;
    Some(Installer {
        url: url.to_owned(),
        size,
        sha256,
    })
}

/// Hỏi GitHub bản mới nhất; trả `Some` chỉ khi nó mới hơn `current`. 404 (chưa có release nào) là
/// "không có bản mới", không phải lỗi.
pub fn check_latest(current: &str) -> Result<Option<Release>, UpdateError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .user_agent(format!("Timbre/{}", env!("CARGO_PKG_VERSION")))
        .timeout_global(Some(TIMEOUT))
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .build(),
        )
        .build()
        .into();
    let response = match agent
        .get(LATEST_URL)
        .header("Accept", "application/vnd.github+json")
        .call()
    {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(e) => return Err(UpdateError::Network(e.to_string())),
    };
    let body = response
        .into_body()
        .with_config()
        .limit(MAX_BODY)
        .read_to_string()
        .map_err(|e| UpdateError::Network(e.to_string()))?;
    Ok(parse_latest(&body)?.filter(|r| is_newer(&r.version, current)))
}

/// Tải bộ cài vào một thư mục mới `<dữ liệu>/Timbre/update/` (xoá sạch các lần tải cũ trước), kiểm dung
/// lượng + SHA-256, trả đường dẫn file. Sai hash thì xoá file. `cancel` bật thì dừng và dọn.
pub fn download_installer(
    installer: &Installer,
    progress: &dyn Fn(u64, u64),
    cancel: &AtomicBool,
) -> Result<PathBuf, UpdateError> {
    let dir = paths::local_data_dir().join("update");
    fetch(
        &dir,
        installer.file_name(),
        &installer.url,
        installer.size,
        &installer.sha256,
        progress,
        cancel,
    )
}

fn fetch(
    dir: &Path,
    file_name: &str,
    url: &str,
    size: u64,
    sha256: &str,
    progress: &dyn Fn(u64, u64),
    cancel: &AtomicBool,
) -> Result<PathBuf, UpdateError> {
    if size == 0 || size > MAX_INSTALLER {
        return Err(UpdateError::TooLarge);
    }
    match std::fs::remove_dir_all(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    std::fs::create_dir_all(dir)?;
    let dest = dir.join(file_name);
    let limits = Limits {
        max_bytes: size,
        fallback_total: size,
        global_timeout: DOWNLOAD_TIMEOUT,
    };
    download::download_to(url, &dest, limits, progress, cancel)?;
    if std::fs::metadata(&dest)?.len() != size {
        let _ = std::fs::remove_file(&dest);
        return Err(UpdateError::HashMismatch);
    }
    verify_installer(&dest, sha256).inspect_err(|e| {
        if matches!(e, UpdateError::HashMismatch) {
            let _ = std::fs::remove_file(&dest);
        }
    })?;
    Ok(dest)
}

/// SHA-256 của file phải bằng `sha256` (hex, không phân biệt hoa thường).
fn verify_installer(path: &Path, sha256: &str) -> Result<(), UpdateError> {
    if download::sha256_file(path)?.eq_ignore_ascii_case(sha256) {
        Ok(())
    } else {
        Err(UpdateError::HashMismatch)
    }
}

/// Kiểm lại hash ngay trước khi chạy (thư mục tải nằm trong %LOCALAPPDATA%, người dùng ghi được), rồi mở
/// bộ cài Inno Setup im lặng: `/SILENT /SUPPRESSMSGBOXES /NORESTART`. Không nâng quyền (bộ cài per-user),
/// không chờ nó. Chỉ Windows; OS khác trả [`UpdateError::Unsupported`].
pub fn launch_installer(path: &Path, sha256: &str) -> Result<(), UpdateError> {
    verify_installer(path, sha256)?;
    spawn_installer(path)
}

#[cfg(windows)]
fn spawn_installer(path: &Path) -> Result<(), UpdateError> {
    std::process::Command::new(path)
        .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
        .spawn()?;
    Ok(())
}

#[cfg(not(windows))]
fn spawn_installer(_path: &Path) -> Result<(), UpdateError> {
    Err(UpdateError::Unsupported)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_parse_and_compare() {
        assert_eq!(parse_version("1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("v0.10.0"), Some((0, 10, 0)));
        assert_eq!(parse_version(" V2.0.1+build5 "), Some((2, 0, 1)));
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert_eq!(parse_version("1.2.3-beta.1"), None);
        assert_eq!(parse_version("abc"), None);
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("v0.10.0", "0.9.9"), "so số, không so chuỗi");
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
        assert!(!is_newer("1.0.0-rc1", "0.1.0"));
        assert!(!is_newer("garbage", "0.1.0"));
    }

    const SAMPLE: &str = r#"{
        "tag_name": "v0.3.0", "name": "Timbre 0.3.0", "draft": false, "prerelease": false,
        "html_url": "https://github.com/duchuynguyen93/timbre/releases/tag/v0.3.0",
        "assets": [], "body": "ghi chú"
    }"#;

    #[test]
    fn parses_a_stable_release() {
        let r = parse_latest(SAMPLE).unwrap().unwrap();
        assert_eq!(r.version, "0.3.0");
        assert_eq!(
            r.url,
            "https://github.com/duchuynguyen93/timbre/releases/tag/v0.3.0"
        );
    }

    #[test]
    fn install_kind_follows_the_uninstaller_next_to_the_exe() {
        let exe = Path::new("apps").join("Timbre").join("timbre.exe");
        let uninstaller = Path::new("apps").join("Timbre").join("unins000.exe");
        assert_eq!(
            install_kind(Some(&exe), |p| p == uninstaller),
            InstallKind::Installed
        );
        assert_eq!(install_kind(Some(&exe), |_| false), InstallKind::Portable);
        // Trình gỡ ở thư mục khác không tính.
        let elsewhere = Path::new("apps").join("unins000.exe");
        assert_eq!(
            install_kind(Some(&exe), |p| p == elsewhere),
            InstallKind::Portable
        );
        assert_eq!(install_kind(None, |_| true), InstallKind::Portable);
    }

    #[test]
    fn drafts_and_prereleases_are_ignored() {
        let draft = SAMPLE.replace("\"draft\": false", "\"draft\": true");
        assert_eq!(parse_latest(&draft).unwrap(), None);
        let pre = SAMPLE.replace("\"prerelease\": false", "\"prerelease\": true");
        assert_eq!(parse_latest(&pre).unwrap(), None);
        let tag = SAMPLE.replace("v0.3.0", "v0.3.0-beta.2");
        assert_eq!(parse_latest(&tag).unwrap(), None);
    }

    #[test]
    fn foreign_urls_fall_back_to_the_releases_page() {
        let evil = SAMPLE.replace("https://github.com/", "https://evil.example/");
        assert_eq!(parse_latest(&evil).unwrap().unwrap().url, RELEASES_PAGE);
        let missing = r#"{"tag_name": "v1.0.0"}"#;
        assert_eq!(parse_latest(missing).unwrap().unwrap().url, RELEASES_PAGE);
    }

    #[test]
    fn malformed_json_is_an_error_not_a_panic() {
        assert!(parse_latest("not json").is_err());
        assert!(parse_latest("{}").is_err());
        assert!(parse_latest("[]").is_err());
    }

    const GOOD_SHA: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn with_asset(name: &str, url: &str, size: &str, digest: &str) -> String {
        format!(
            r#"{{
            "tag_name": "v0.3.0", "draft": false, "prerelease": false,
            "html_url": "https://github.com/duchuynguyen93/timbre/releases/tag/v0.3.0",
            "assets": [
                {{"name": "Timbre-0.3.0-portable.zip", "size": 5,
                  "browser_download_url": "{DOWNLOAD_PREFIX}v0.3.0/Timbre-0.3.0-portable.zip",
                  "digest": "sha256:{GOOD_SHA}"}},
                {{"name": "{name}", "size": {size}, "browser_download_url": "{url}", "digest": {digest}}}
            ]
        }}"#
        )
    }

    fn good_url() -> String {
        format!("{DOWNLOAD_PREFIX}v0.3.0/Timbre-0.3.0-setup.exe")
    }

    fn installer_of(json: &str) -> Option<Installer> {
        parse_latest(json).unwrap().unwrap().installer
    }

    #[test]
    fn good_asset_gives_an_installer() {
        let json = with_asset(
            "Timbre-0.3.0-setup.exe",
            &good_url(),
            "1234567",
            &format!("\"sha256:{}\"", GOOD_SHA.to_uppercase()),
        );
        let i = installer_of(&json).unwrap();
        assert_eq!(i.url, good_url());
        assert_eq!(i.size, 1_234_567);
        assert_eq!(i.sha256, GOOD_SHA, "hex được chuẩn hoá thành chữ thường");
        assert_eq!(i.file_name(), "Timbre-0.3.0-setup.exe");
    }

    #[test]
    fn release_without_assets_has_no_installer() {
        assert_eq!(parse_latest(SAMPLE).unwrap().unwrap().installer, None);
    }

    #[test]
    fn wrong_asset_name_gives_none() {
        let digest = format!("\"sha256:{GOOD_SHA}\"");
        // Tên của bản khác, hoặc tên lạ: không đoán.
        for name in [
            "Timbre-0.2.9-setup.exe",
            "setup.exe",
            "Timbre-0.3.0-setup.exe.zip",
        ] {
            let json = with_asset(name, &good_url(), "100", &digest);
            assert_eq!(installer_of(&json), None, "{name}");
        }
    }

    #[test]
    fn foreign_or_mismatched_download_urls_give_none() {
        let digest = format!("\"sha256:{GOOD_SHA}\"");
        for url in [
            "https://evil.example/duchuynguyen93/timbre/releases/download/v0.3.0/Timbre-0.3.0-setup.exe",
            "http://github.com/duchuynguyen93/timbre/releases/download/v0.3.0/Timbre-0.3.0-setup.exe",
            "https://github.com/someone/else/releases/download/v0.3.0/Timbre-0.3.0-setup.exe",
            // Đúng repo nhưng không trỏ tới file tên đó.
            &format!("{DOWNLOAD_PREFIX}v0.3.0/other.exe"),
        ] {
            let json = with_asset("Timbre-0.3.0-setup.exe", url, "100", &digest);
            assert_eq!(installer_of(&json), None, "{url}");
        }
    }

    #[test]
    fn missing_or_invalid_digest_gives_none() {
        for digest in [
            "null".to_owned(),
            "\"\"".to_owned(),
            format!("\"{GOOD_SHA}\""),
            format!("\"sha1:{GOOD_SHA}\""),
            format!("\"sha256:{}\"", &GOOD_SHA[..63]),
            format!("\"sha256:{}g\"", &GOOD_SHA[..63]),
            "42".to_owned(),
        ] {
            let json = with_asset("Timbre-0.3.0-setup.exe", &good_url(), "100", &digest);
            assert_eq!(installer_of(&json), None, "{digest}");
        }
        let no_digest = r#"{"tag_name":"v0.3.0","assets":[{"name":"Timbre-0.3.0-setup.exe","size":100,
            "browser_download_url":"https://github.com/duchuynguyen93/timbre/releases/download/v0.3.0/Timbre-0.3.0-setup.exe"}]}"#;
        assert_eq!(installer_of(no_digest), None);
    }

    #[test]
    fn size_zero_or_over_100_mb_gives_none() {
        let digest = format!("\"sha256:{GOOD_SHA}\"");
        for size in ["0", "104857601", "-5", "\"12\"", "null"] {
            let json = with_asset("Timbre-0.3.0-setup.exe", &good_url(), size, &digest);
            assert_eq!(installer_of(&json), None, "{size}");
        }
        let json = with_asset("Timbre-0.3.0-setup.exe", &good_url(), "104857600", &digest);
        assert!(installer_of(&json).is_some(), "đúng 100 MB vẫn được");
    }

    #[test]
    fn a_broken_installer_does_not_hide_the_release() {
        let json = with_asset("Timbre-0.3.0-setup.exe", &good_url(), "0", "null");
        let r = parse_latest(&json).unwrap().unwrap();
        assert_eq!(r.version, "0.3.0");
        assert_eq!(r.installer, None);
    }

    /// Máy chủ cục bộ trả `body` cho `conns` kết nối. `with_len = false` thì không khai Content-Length.
    fn serve(body: Vec<u8>, with_len: bool, conns: usize) -> String {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for conn in listener.incoming().take(conns) {
                let mut s = conn.unwrap();
                let mut req = [0u8; 1024];
                let _ = s.read(&mut req);
                let head = if with_len {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                } else {
                    "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_owned()
                };
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(&body);
            }
        });
        format!("http://127.0.0.1:{port}/Timbre-0.3.0-setup.exe")
    }

    fn sha_of(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        download::to_hex(&Sha256::digest(bytes))
    }

    const NAME: &str = "Timbre-0.3.0-setup.exe";

    #[test]
    fn download_good_file_is_verified_and_old_downloads_are_cleaned() {
        let body = vec![9u8; 50_000];
        let url = serve(body.clone(), true, 1);
        let dir = tempfile::tempdir().unwrap();
        let dl = dir.path().join("update");
        std::fs::create_dir_all(&dl).unwrap();
        std::fs::write(dl.join("Timbre-0.1.0-setup.exe"), b"old").unwrap();
        let seen = std::sync::atomic::AtomicU64::new(0);
        let progress =
            |done: u64, _total: u64| seen.store(done, std::sync::atomic::Ordering::Relaxed);
        let p = fetch(
            &dl,
            NAME,
            &url,
            body.len() as u64,
            &sha_of(&body),
            &progress,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(p, dl.join(NAME));
        assert_eq!(std::fs::read(&p).unwrap(), body);
        assert_eq!(seen.load(std::sync::atomic::Ordering::Relaxed), 50_000);
        assert!(!dl.join("Timbre-0.1.0-setup.exe").exists(), "bản cũ bị dọn");
        assert!(!dl.join(format!("{NAME}.part")).exists());
        // Hash đúng thì launch không báo HashMismatch (OS khác Windows: Unsupported).
        let r = launch_installer(&p, &sha_of(&body));
        assert!(!matches!(r, Err(UpdateError::HashMismatch)), "{r:?}");
    }

    #[test]
    fn hash_mismatch_deletes_the_file() {
        let body = vec![1u8; 4_000];
        let url = serve(body.clone(), true, 1);
        let dir = tempfile::tempdir().unwrap();
        let r = fetch(
            dir.path(),
            NAME,
            &url,
            body.len() as u64,
            GOOD_SHA,
            &|_, _| {},
            &AtomicBool::new(false),
        );
        assert!(matches!(r, Err(UpdateError::HashMismatch)), "{r:?}");
        assert!(!dir.path().join(NAME).exists());
        assert!(!dir.path().join(format!("{NAME}.part")).exists());
    }

    #[test]
    fn size_that_differs_from_the_release_is_rejected() {
        // Server gửi ít hơn dung lượng công bố: không được coi là tải xong.
        let body = vec![1u8; 3_000];
        let url = serve(body.clone(), true, 1);
        let dir = tempfile::tempdir().unwrap();
        let r = fetch(
            dir.path(),
            NAME,
            &url,
            4_000,
            &sha_of(&body),
            &|_, _| {},
            &AtomicBool::new(false),
        );
        assert!(matches!(r, Err(UpdateError::HashMismatch)), "{r:?}");
        assert!(!dir.path().join(NAME).exists());
    }

    #[test]
    fn too_large_by_header_or_by_stream_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        for with_len in [true, false] {
            let url = serve(vec![7u8; 200_000], with_len, 1);
            let r = fetch(
                dir.path(),
                NAME,
                &url,
                100_000,
                GOOD_SHA,
                &|_, _| {},
                &AtomicBool::new(false),
            );
            assert!(matches!(r, Err(UpdateError::TooLarge)), "{with_len}: {r:?}");
            assert!(!dir.path().join(NAME).exists());
            assert!(!dir.path().join(format!("{NAME}.part")).exists());
        }
        // Dung lượng công bố vượt trần 100 MB: từ chối ngay, không kết nối.
        let r = fetch(
            dir.path(),
            NAME,
            "http://127.0.0.1:1/x",
            MAX_INSTALLER + 1,
            GOOD_SHA,
            &|_, _| {},
            &AtomicBool::new(false),
        );
        assert!(matches!(r, Err(UpdateError::TooLarge)), "{r:?}");
    }

    #[test]
    fn cancel_stops_and_cleans_up() {
        let body = vec![1u8; 4_000];
        let url = serve(body.clone(), true, 1);
        let dir = tempfile::tempdir().unwrap();
        let r = fetch(
            dir.path(),
            NAME,
            &url,
            body.len() as u64,
            &sha_of(&body),
            &|_, _| {},
            &AtomicBool::new(true),
        );
        assert!(matches!(r, Err(UpdateError::Cancelled)), "{r:?}");
        assert!(!dir.path().join(NAME).exists());
        assert!(!dir.path().join(format!("{NAME}.part")).exists());
    }

    #[test]
    fn launch_refuses_a_tampered_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(NAME);
        std::fs::write(&p, b"da bi thay").unwrap();
        let r = launch_installer(&p, GOOD_SHA);
        assert!(matches!(r, Err(UpdateError::HashMismatch)), "{r:?}");
        let missing = launch_installer(&dir.path().join("none.exe"), GOOD_SHA);
        assert!(matches!(missing, Err(UpdateError::Io(_))), "{missing:?}");
    }

    #[cfg(not(windows))]
    #[test]
    fn launching_is_unsupported_off_windows() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(NAME);
        std::fs::write(&p, b"abc").unwrap();
        let r = launch_installer(&p, GOOD_SHA);
        assert!(matches!(r, Err(UpdateError::Unsupported)), "{r:?}");
    }

    /// Chạy thật: `cargo test -p timbre-platform -- --ignored update`.
    #[test]
    #[ignore = "gọi mạng"]
    fn live_check_does_not_error_when_no_release() {
        let r = check_latest("999.0.0");
        assert!(matches!(r, Ok(None)), "{r:?}");
    }
}
