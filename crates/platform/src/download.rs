//! Luồng tải file dùng chung cho `cable` (gói VB-Cable) và `update` (bộ cài Timbre): ghi qua file
//! `*.part`, đổi tên khi xong, chặn trên dung lượng, huỷ được, báo tiến độ. Không biết gì về hash hay
//! ý nghĩa của file; việc kiểm tra nằm ở nơi gọi.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

#[derive(Debug)]
pub(crate) enum StreamError {
    Network(String),
    TooLarge,
    Cancelled,
    Io(std::io::Error),
}

impl From<std::io::Error> for StreamError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// Giới hạn của một lần tải.
#[derive(Clone, Copy)]
pub(crate) struct Limits {
    /// Trần cứng (byte): `Content-Length` hoặc số byte thực nhận vượt thì `TooLarge`.
    pub max_bytes: u64,
    /// Tổng hiển thị khi server không khai `Content-Length`.
    pub fallback_total: u64,
    /// Thời gian tối đa cho cả lần tải.
    pub global_timeout: Duration,
}

pub(crate) fn to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// SHA-256 (hex thường) của một file, đọc từng khúc.
pub(crate) fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut f = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(to_hex(&hasher.finalize()))
}

/// Tải `url` về `dest` (qua `dest.part`, xong mới đổi tên). Lỗi hay huỷ thì xoá file tạm.
/// `progress(đã_tải, tổng)`.
pub(crate) fn download_to(
    url: &str,
    dest: &Path,
    limits: Limits,
    progress: &dyn Fn(u64, u64),
    cancel: &AtomicBool,
) -> Result<(), StreamError> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut part_name = dest.as_os_str().to_owned();
    part_name.push(".part");
    let part = PathBuf::from(part_name);

    match stream_to(url, &part, limits, progress, cancel) {
        Ok(()) => fs::rename(&part, dest).map_err(StreamError::from),
        Err(e) => {
            let _ = fs::remove_file(&part);
            Err(e)
        }
    }
}

fn stream_to(
    url: &str,
    part: &Path,
    limits: Limits,
    progress: &dyn Fn(u64, u64),
    cancel: &AtomicBool,
) -> Result<(), StreamError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .user_agent(format!("Timbre/{}", env!("CARGO_PKG_VERSION")))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_per_read(Some(Duration::from_secs(20)))
        .timeout_global(Some(limits.global_timeout))
        // native-tls: SChannel trên Windows, Security.framework trên macOS (không cần build C).
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .build(),
        )
        .build()
        .into();
    let response = agent
        .get(url)
        .call()
        .map_err(|e| StreamError::Network(e.to_string()))?;
    let total = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    if total.is_some_and(|t| t > limits.max_bytes) {
        return Err(StreamError::TooLarge);
    }
    let shown_total = total.unwrap_or(limits.fallback_total);
    // into_reader() không giới hạn dung lượng: trần nằm ở vòng đọc bên dưới.
    let mut body = response.into_body().into_reader();
    let mut out = File::create(part)?;
    let mut buf = [0u8; 16 * 1024];
    let mut done: u64 = 0;
    progress(0, shown_total);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(StreamError::Cancelled);
        }
        let n = body
            .read(&mut buf)
            .map_err(|e| StreamError::Network(e.to_string()))?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > limits.max_bytes {
            return Err(StreamError::TooLarge);
        }
        out.write_all(&buf[..n])?;
        progress(done, shown_total.max(done));
    }
    out.sync_all()?;
    Ok(())
}
