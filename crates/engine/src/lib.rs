//! Real-time audio I/O for Timbre: microphone -> [`Processor`] -> virtual cable (+ monitor).
//!
//! Layout:
//! - [`convert`], [`drift`], [`resample`], [`capture`], [`playout`]: the logic, free of cpal and
//!   unit-tested (including a 10 minute two-clock drift simulation).
//! - `host`: the thin cpal layer. A dedicated "audio host" thread owns every `cpal::Stream`.
//!
//! Data path: capture callback (downmix, resample to 48 kHz, process in blocks <= [`MAX_BLOCK`],
//! push to one ring per output) -> playback callbacks (pull from the ring, absorb clock drift with
//! a fractional-ratio cubic reader, resample to the device rate, upmix).

pub mod capture;
pub mod convert;
pub mod devices;
pub mod drift;
mod engine;
mod error;
mod host;
pub mod playback;
pub mod playout;
pub mod resample;
mod shared;

pub use devices::{
    DeviceInfo, find_virtual_cable, is_virtual_device, list_inputs, list_outputs,
    looks_like_bluetooth_handsfree,
};
pub use engine::{Engine, EngineConfig, EngineStats, Route};
pub use error::{DeviceCause, EngineError, classify};
pub use playback::{ClipRenderer, PlaybackHandle, play_clip};

/// Internal sample rate (mono `f32`) seen by the [`Processor`].
pub const ENGINE_RATE: u32 = 48_000;
/// `Processor::process` never receives more than this many samples at once.
pub const MAX_BLOCK: usize = 512;
/// A ring fuller than this many times the target is cut back to the target.
pub(crate) const OVERFLOW_FACTOR: usize = 3;

/// The voice chain, seen from the engine. Lives on the capture callback thread.
pub trait Processor: Send + 'static {
    /// Control message delivered through a lock-free queue (see [`Engine::send`]).
    type Command: Send + 'static;
    /// Processes mono 48 kHz audio in place. Real-time safe: no allocation, locks or I/O.
    fn process(&mut self, buf: &mut [f32]);
    /// Applies a command. Called on the capture thread, between blocks.
    fn command(&mut self, cmd: Self::Command);
    /// Called once, before any audio flows: the real sample rate of the microphone.
    fn set_source_rate(&mut self, hz: u32);
    /// Delay the processor adds, in 48 kHz samples (added to the reported latency).
    fn latency_samples(&self) -> usize;
}
