//! Kiểm tra bản mới trên GitHub Releases. Chỉ hỏi (một GET), không tải và không cài gì.
//! Chạy ở luồng nền của app; hàm [`check_latest`] chặn tối đa [`TIMEOUT`].

use std::time::Duration;

const LATEST_URL: &str = "https://api.github.com/repos/duchuynguyen93/timbre/releases/latest";
/// Trang release dự phòng khi GitHub không trả `html_url` hợp lệ.
pub const RELEASES_PAGE: &str = "https://github.com/duchuynguyen93/timbre/releases/latest";
pub const TIMEOUT: Duration = Duration::from_secs(10);
/// Trả lời của GitHub nhỏ (vài KB); chặn trên để không đọc bừa.
const MAX_BODY: u64 = 512 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Bản "x.y.z" (đã bỏ tiền tố `v`).
    pub version: String,
    /// Trang release để mở bằng trình duyệt.
    pub url: String,
}

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("lỗi mạng: {0}")]
    Network(String),
    #[error("trả lời không đọc được: {0}")]
    Parse(String),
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
    Ok(Some(Release {
        version: format!("{major}.{minor}.{patch}"),
        url: url.to_owned(),
    }))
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

    /// Chạy thật: `cargo test -p timbre-platform -- --ignored update`.
    #[test]
    #[ignore = "gọi mạng"]
    fn live_check_does_not_error_when_no_release() {
        let r = check_latest("999.0.0");
        assert!(matches!(r, Ok(None)), "{r:?}");
    }
}
