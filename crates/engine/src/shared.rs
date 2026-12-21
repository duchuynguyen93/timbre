//! State shared between the audio callbacks, the host thread and `Engine::stats`. The callbacks
//! only touch atomics; the error slot is a `Mutex` used exclusively from the (non-real-time)
//! stream error callbacks and from `stats()`.

use parking_lot::Mutex;

use crate::engine::Route;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

/// `f32` stored in an `AtomicU32`.
#[derive(Debug, Default)]
pub struct AtomicF32(AtomicU32);

impl AtomicF32 {
    pub fn load(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
    pub fn store(&self, v: f32) {
        self.0.store(v.to_bits(), Relaxed);
    }
    pub fn take(&self) -> f32 {
        f32::from_bits(self.0.swap(0, Relaxed))
    }
    /// Raises the stored peak to the largest finite `|x|` in `block`. Non-negative floats order
    /// like their bit patterns, so an integer `fetch_max` is a correct float max.
    pub fn raise_to_peak_of(&self, block: &[f32]) {
        let mut peak = 0.0f32;
        for &x in block {
            let a = x.abs();
            if a.is_finite() && a > peak {
                peak = a;
            }
        }
        self.0.fetch_max(peak.to_bits(), Relaxed);
    }
}

#[derive(Debug, Default)]
pub struct Shared {
    pub in_peak: AtomicF32,
    pub out_peak: AtomicF32,
    pub xruns: AtomicU64,
    pub dropped: AtomicU64,
    /// Smoothed fill of the main ring, in 48 kHz frames.
    pub fill_frames: AtomicF32,
    /// `Processor::latency_samples()` plus the input resampler delay, in 48 kHz samples.
    pub engine_latency_samples: AtomicU32,
    /// Latency of the main output resampler, in milliseconds.
    pub out_resampler_ms: AtomicF32,
    pub in_callback_frames: AtomicU32,
    pub out_callback_frames: AtomicU32,
    pub input_rate: AtomicU32,
    pub output_rate: AtomicU32,
    /// 0 when there is no monitor stream.
    pub monitor_rate: AtomicU32,
    pub running: AtomicBool,
    pub error: Mutex<Option<String>>,
    /// Real devices opened; written once by the host thread before streaming starts.
    pub route: Mutex<Route>,
}

impl Shared {
    /// Records a fatal stream error and marks the engine as not running.
    pub fn fail(&self, message: String) {
        self.running.store(false, Relaxed);
        let mut slot = self.error.lock();
        if slot.is_none() {
            *slot = Some(message);
        }
    }
}
