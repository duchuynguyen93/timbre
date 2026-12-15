//! timbre-dsp: chuỗi xử lý giọng thuần DSP (48 kHz mono f32), không I/O.

mod bandwidth;
mod biquad;
mod calibration;
mod chain;
mod character;
mod clearmic;
mod denoise;
mod dynamics;
mod eq3;
mod params;
mod preset;
mod psola;
mod reverb;
mod status;
mod strong;
mod util;
mod voice;

pub const SAMPLE_RATE: u32 = 48_000;

pub use chain::{ChainCommand, VoiceChain};
pub use params::{BandSource, ChainParams, ClearMicParams, DenoiseEngine, LatencyMode};
pub use preset::{Preset, PresetGroup, UserPreset, builtin_presets};
pub use status::{AtomicF32, CalibrationShared, CalibrationState, ChainStatus};

/// Đối tượng nội bộ lộ ra để test/bench đo; không phải API ổn định.
#[doc(hidden)]
pub mod internals {
    pub use crate::biquad::*;
    pub use crate::clearmic::BAND_HZ;
    pub use crate::voice::make_stretch;
}
