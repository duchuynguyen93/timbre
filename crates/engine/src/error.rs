//! Errors returned by [`Engine::start`](crate::Engine::start).

/// Why the engine could not start.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("no default {0} audio device")]
    NoDefaultDevice(&'static str),
    #[error("only virtual audio inputs exist (e.g. CABLE Output); no real microphone")]
    NoRealInput,
    #[error("only virtual audio outputs exist; no real headphones or speakers")]
    NoRealOutput,
    #[error("{kind} device not found: \"{name}\"")]
    DeviceNotFound { kind: &'static str, name: String },
    #[error("cannot query the {kind} device \"{name}\": {reason}")]
    DeviceConfig {
        kind: &'static str,
        name: String,
        reason: String,
    },
    #[error("unsupported sample format on the {kind} device \"{name}\": {format}")]
    UnsupportedFormat {
        kind: &'static str,
        name: String,
        format: String,
    },
    #[error("failed to build the {kind} stream on \"{name}\": {reason}")]
    BuildStream {
        kind: &'static str,
        name: String,
        reason: String,
    },
    #[error("failed to start the {kind} stream on \"{name}\": {reason}")]
    PlayStream {
        kind: &'static str,
        name: String,
        reason: String,
    },
    #[error("failed to create the resampler: {0}")]
    Resampler(String),
    #[error("the audio host thread failed: {0}")]
    HostThread(String),
}

/// Nguyên nhân thường gặp, đoán từ lời báo của backend (cpal/WASAPI/CoreAudio).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceCause {
    /// Ứng dụng khác đang giữ độc quyền.
    InUse,
    /// Hệ điều hành từ chối quyền truy cập.
    AccessDenied,
    /// Thiết bị bị ngắt / vô hiệu / không còn.
    Gone,
    Other,
}

/// Lời báo của cpal kèm loại lỗi nó đã phân (vd "… [DeviceBusy]") để [`classify`] đọc được.
/// Trên Windows cpal đổi HRESULT thành `io::Error` nên mã hiện dạng thập phân
/// ("os error -2004287478"), không phải hex.
pub(crate) fn backend_reason(e: &cpal::Error) -> String {
    format!("{e} [{:?}]", e.kind())
}

/// Đoán nguyên nhân từ chuỗi lỗi của backend (không phân biệt hoa thường).
pub fn classify(reason: &str) -> DeviceCause {
    let r = reason.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| r.contains(n));
    // Từ chối quyền và độc quyền xét trước: "not available" quá chung chung.
    if has(&[
        "[permissiondenied]",
        "0x80070005",
        "-2147024891",
        "access is denied",
        "access denied",
        "permission",
    ]) {
        DeviceCause::AccessDenied
    } else if has(&[
        "[devicebusy]",
        "0x8889000a",
        "-2004287478",
        "in use",
        "exclusive",
    ]) {
        DeviceCause::InUse
    } else if has(&[
        "[devicenotavailable]",
        "[streaminvalidated]",
        "[devicechanged]",
        "0x88890004",
        "-2004287484",
        "invalidated",
        "no longer available",
        "not available",
        "not found",
    ]) {
        DeviceCause::Gone
    } else {
        DeviceCause::Other
    }
}

impl EngineError {
    /// Nguyên nhân đoán được của lỗi mở thiết bị.
    pub fn cause(&self) -> DeviceCause {
        match self {
            Self::DeviceConfig { reason, .. }
            | Self::BuildStream { reason, .. }
            | Self::PlayStream { reason, .. } => classify(reason),
            Self::DeviceNotFound { .. } => DeviceCause::Gone,
            _ => DeviceCause::Other,
        }
    }

    /// Loại thiết bị ("input"/"output"/"playback") nếu biến thể có.
    pub fn kind(&self) -> Option<&'static str> {
        match self {
            Self::DeviceNotFound { kind, .. }
            | Self::DeviceConfig { kind, .. }
            | Self::UnsupportedFormat { kind, .. }
            | Self::BuildStream { kind, .. }
            | Self::PlayStream { kind, .. } => Some(kind),
            _ => None,
        }
    }

    /// Lời báo gốc của backend (với `UnsupportedFormat` là tên định dạng).
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::DeviceConfig { reason, .. }
            | Self::BuildStream { reason, .. }
            | Self::PlayStream { reason, .. } => Some(reason),
            Self::UnsupportedFormat { format, .. } => Some(format),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_each_branch() {
        assert_eq!(classify("HRESULT 0x8889000A"), DeviceCause::InUse);
        assert_eq!(classify("The device is IN USE"), DeviceCause::InUse);
        assert_eq!(classify("Exclusive mode taken"), DeviceCause::InUse);
        assert_eq!(
            classify("Access is denied. (0x80070005)"),
            DeviceCause::AccessDenied
        );
        assert_eq!(classify("ACCESS DENIED"), DeviceCause::AccessDenied);
        assert_eq!(classify("Permission required"), DeviceCause::AccessDenied);
        assert_eq!(classify("0x88890004"), DeviceCause::Gone);
        assert_eq!(classify("device Invalidated"), DeviceCause::Gone);
        assert_eq!(classify("no longer available"), DeviceCause::Gone);
        assert_eq!(classify("Not Found"), DeviceCause::Gone);
        assert_eq!(classify("something odd"), DeviceCause::Other);
        // Dạng cpal thật trên Windows: io::Error thập phân + loại lỗi cpal.
        assert_eq!(
            classify("Failed to initialize audio client: (os error -2004287478) [DeviceBusy]"),
            DeviceCause::InUse
        );
        assert_eq!(
            classify(
                "Failed to build audio client: Access is denied. (os error -2147024891) [BackendError]"
            ),
            DeviceCause::AccessDenied
        );
        assert_eq!(
            classify("x (os error -2147024891)"),
            DeviceCause::AccessDenied
        );
        assert_eq!(classify("x [DeviceNotAvailable]"), DeviceCause::Gone);
        assert_eq!(classify("x (os error -2004287484)"), DeviceCause::Gone);
        assert_eq!(
            classify("Failed to build audio client: odd [BackendError]"),
            DeviceCause::Other
        );
    }

    #[test]
    fn denied_and_in_use_win_over_gone() {
        assert_eq!(
            classify("not available: access denied"),
            DeviceCause::AccessDenied
        );
        assert_eq!(classify("device not available, in use"), DeviceCause::InUse);
    }

    #[test]
    fn error_accessors() {
        let e = EngineError::BuildStream {
            kind: "output",
            name: "x".into(),
            reason: "0x8889000a".into(),
        };
        assert_eq!(e.cause(), DeviceCause::InUse);
        assert_eq!(e.kind(), Some("output"));
        assert_eq!(e.reason(), Some("0x8889000a"));
        let u = EngineError::UnsupportedFormat {
            kind: "input",
            name: "x".into(),
            format: "I24".into(),
        };
        assert_eq!(u.cause(), DeviceCause::Other);
        assert_eq!(u.reason(), Some("I24"));
        let n = EngineError::DeviceNotFound {
            kind: "input",
            name: "x".into(),
        };
        assert_eq!(n.cause(), DeviceCause::Gone);
        assert_eq!(n.reason(), None);
        assert_eq!(EngineError::NoDefaultDevice("input").kind(), None);
    }
}
