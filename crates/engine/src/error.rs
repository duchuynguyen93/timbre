//! Errors returned by [`Engine::start`](crate::Engine::start).

/// Why the engine could not start.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("no default {0} audio device")]
    NoDefaultDevice(&'static str),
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
