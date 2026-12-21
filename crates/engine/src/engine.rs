//! The public `Engine` handle: starts the audio host thread and exposes stats and commands.

use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;

use rtrb::{Producer, RingBuffer};

use crate::error::EngineError;
use crate::host;
use crate::shared::Shared;
use crate::{ENGINE_RATE, Processor};

const COMMAND_CAPACITY: usize = 256;

/// Which devices to use. `None` means the system default; for the microphone and the monitor a
/// virtual default (CABLE Output / Input) is skipped in favour of the first real device.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineConfig {
    /// Capture device name (exact match).
    pub input: Option<String>,
    /// Main output (typically the virtual cable), exact match.
    pub output: Option<String>,
    /// Monitor output (the user's headphones), exact match. Only used when `monitor_enabled`.
    pub monitor: Option<String>,
    pub monitor_enabled: bool,
    /// Ring fill the drift controller aims for (clamped to 10..1000 ms).
    pub target_buffer_ms: f32,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            input: None,
            output: None,
            monitor: None,
            monitor_enabled: false,
            target_buffer_ms: 40.0,
        }
    }
}

impl EngineConfig {
    /// Target ring fill in 48 kHz frames.
    pub(crate) fn target_frames(&self) -> usize {
        let ms = if self.target_buffer_ms.is_finite() {
            self.target_buffer_ms.clamp(10.0, 1000.0)
        } else {
            40.0
        };
        (ms * ENGINE_RATE as f32 / 1000.0).round() as usize
    }
}

/// The real devices a running engine opened (names as the OS reports them), after resolving
/// "default" to the concrete endpoint. What the user hears is routed from `input` to `output`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Route {
    pub input: String,
    pub output: String,
    /// `None` when listening back is off.
    pub monitor: Option<String>,
}

/// Snapshot of the engine's state. Peaks cover the time since the previous `stats()` call.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineStats {
    /// Microphone peak before processing, `0.0..`.
    pub in_peak: f32,
    /// Peak sent to the main output.
    pub out_peak: f32,
    pub input_rate: u32,
    pub output_rate: u32,
    pub monitor_rate: Option<u32>,
    /// Smoothed fill of the main ring.
    pub fill_ms: f32,
    /// Underruns (main + monitor, plus device-reported glitches).
    pub xruns: u64,
    /// Samples lost to a full ring or to an over-full ring being cut back.
    pub dropped: u64,
    /// Mic buffer + processor/resampler delay + ring fill + output buffer, in milliseconds.
    pub est_latency_ms: f32,
    pub running: bool,
    pub error: Option<String>,
}

pub struct Engine<P: Processor> {
    commands: Producer<P::Command>,
    shared: Arc<Shared>,
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl<P: Processor> Engine<P> {
    /// Opens the devices and starts streaming. Returns once the streams are playing, or with the
    /// reason they could not be opened. Nothing is left running on error.
    pub fn start(config: EngineConfig, processor: P) -> Result<Self, EngineError> {
        let (cmd_tx, cmd_rx) = RingBuffer::new(COMMAND_CAPACITY);
        let shared = Arc::new(Shared::default());
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), EngineError>>();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();

        let thread_shared = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("timbre-audio-host".into())
            .spawn(move || {
                // The streams live and die on this thread (cpal::Stream is not Send everywhere).
                match host::build(&config, processor, cmd_rx, &thread_shared) {
                    Ok(streams) => {
                        let _ = ready_tx.send(Ok(()));
                        // Returns on stop() or when the Engine is dropped.
                        let _ = stop_rx.recv();
                        thread_shared.running.store(false, Relaxed);
                        drop(streams);
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| EngineError::HostThread(e.to_string()))?;

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                commands: cmd_tx,
                shared,
                stop: Some(stop_tx),
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                Err(EngineError::HostThread(
                    "the audio host thread exited during start-up".into(),
                ))
            }
        }
    }

    /// Queues a command for the processor. `false` when the queue is full (command dropped).
    pub fn send(&mut self, cmd: P::Command) -> bool {
        self.commands.push(cmd).is_ok()
    }

    /// The devices actually opened.
    pub fn route(&self) -> Route {
        self.shared.route.lock().clone()
    }

    pub fn stats(&self) -> EngineStats {
        let s = &self.shared;
        let rate = |v: u32| v.max(1) as f32;
        let in_rate = s.input_rate.load(Relaxed);
        let out_rate = s.output_rate.load(Relaxed);
        let fill_ms = s.fill_frames.load() * 1000.0 / ENGINE_RATE as f32;
        let est_latency_ms = s.in_callback_frames.load(Relaxed) as f32 * 1000.0 / rate(in_rate)
            + s.engine_latency_samples.load(Relaxed) as f32 * 1000.0 / ENGINE_RATE as f32
            + fill_ms
            + s.out_resampler_ms.load()
            + s.out_callback_frames.load(Relaxed) as f32 * 1000.0 / rate(out_rate);
        let monitor = s.monitor_rate.load(Relaxed);
        EngineStats {
            in_peak: s.in_peak.take(),
            out_peak: s.out_peak.take(),
            input_rate: in_rate,
            output_rate: out_rate,
            monitor_rate: (monitor != 0).then_some(monitor),
            fill_ms,
            xruns: s.xruns.load(Relaxed),
            dropped: s.dropped.load(Relaxed),
            est_latency_ms,
            running: s.running.load(Relaxed),
            error: s.error.lock().clone(),
        }
    }

    /// Stops the streams and joins the host thread.
    pub fn stop(self) {
        drop(self);
    }
}

impl<P: Processor> Drop for Engine<P> {
    fn drop(&mut self) {
        // Dropping the sender also wakes the host thread.
        drop(self.stop.take());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
