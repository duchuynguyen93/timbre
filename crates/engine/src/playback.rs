//! One-shot clip playback to an output device (listening to a test recording).
//!
//! [`ClipRenderer`] is the pure part (clip -> device-rate mono, no cpal, unit-tested);
//! [`play_clip`] wraps it in a cpal stream owned by a dedicated thread. The clip never goes
//! through the virtual microphone: the caller picks the listening device.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{SampleFormat, SizedSample, Stream};

use crate::convert::{Sample32, upmix_mono};
use crate::devices::{Direction, Role};
use crate::error::EngineError;
use crate::host::{Opened, on_stream_error, open, unsupported};
use crate::resample::PullResampler;
use crate::shared::Shared;

/// Frames rendered per step in the playback callback (bounds the scratch buffer).
const STEP: usize = 1024;

/// Reads a mono clip block by block at the device rate. Allocation-free after construction.
pub struct ClipRenderer {
    clip: Arc<[f32]>,
    pos: usize,
    resampler: Option<PullResampler>,
    produced: usize,
    total: usize,
}

impl ClipRenderer {
    /// `rate`: sample rate of `clip`; `device_rate`: rate of the output stream.
    pub fn new(clip: Arc<[f32]>, rate: u32, device_rate: u32) -> Result<Self, EngineError> {
        let rate = rate.max(1);
        let resampler = if rate == device_rate {
            None
        } else {
            Some(PullResampler::new(rate, device_rate)?)
        };
        let total = (clip.len() as u64 * u64::from(device_rate)).div_ceil(u64::from(rate)) as usize;
        Ok(Self {
            clip,
            pos: 0,
            resampler,
            produced: 0,
            total,
        })
    }

    /// Output frames the whole clip lasts at the device rate.
    pub fn total_frames(&self) -> usize {
        self.total
    }

    pub fn finished(&self) -> bool {
        self.produced >= self.total
    }

    /// Fills `out` with the next frames, silence once the clip is over. Returns `true` when the
    /// clip has been fully rendered (this call included).
    pub fn render(&mut self, out: &mut [f32]) -> bool {
        let live = out.len().min(self.total - self.produced);
        let (head, tail) = out.split_at_mut(live);
        match &mut self.resampler {
            None => {
                let end = (self.pos + live).min(self.clip.len());
                let got = end - self.pos;
                head[..got].copy_from_slice(&self.clip[self.pos..end]);
                head[got..].fill(0.0);
                self.pos = end;
            }
            Some(r) => {
                let (clip, pos) = (&self.clip, &mut self.pos);
                r.render(head, |dst| {
                    // Past the end the source is padded with zeros so the filter tail is flushed.
                    let end = (*pos + dst.len()).min(clip.len());
                    let got = end.saturating_sub(*pos);
                    dst[..got].copy_from_slice(&clip[*pos..*pos + got]);
                    dst[got..].fill(0.0);
                    *pos = end;
                    true
                });
            }
        }
        tail.fill(0.0);
        self.produced += live;
        self.finished()
    }
}

/// Handle of a running one-shot playback. Dropping it stops the sound.
pub struct PlaybackHandle {
    stop: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl PlaybackHandle {
    /// The clip has played to the end (or the stream failed).
    pub fn is_finished(&self) -> bool {
        self.finished.load(Relaxed)
    }

    /// Stops the sound and waits for the audio thread to let go of the device.
    pub fn stop(mut self) {
        self.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for PlaybackHandle {
    fn drop(&mut self) {
        // The thread notices within ~10 ms and releases the device by itself.
        self.stop.store(true, Relaxed);
    }
}

struct PlayState {
    renderer: ClipRenderer,
    mono: Vec<f32>,
    channels: usize,
    finished: Arc<AtomicBool>,
}

impl PlayState {
    fn fill<T: Sample32>(&mut self, data: &mut [T]) {
        let channels = self.channels;
        for chunk in data.chunks_mut(channels * STEP) {
            let frames = chunk.len() / channels;
            let mono = &mut self.mono[..frames];
            if self.renderer.render(mono) {
                self.finished.store(true, Relaxed);
            }
            upmix_mono(mono, channels, chunk);
        }
    }
}

fn build_typed<T: SizedSample + Sample32>(
    o: &Opened,
    mut state: PlayState,
    errors: Arc<Shared>,
) -> Result<Stream, EngineError> {
    o.device
        .build_output_stream(
            o.config,
            move |data: &mut [T], _| state.fill(data),
            move |e| on_stream_error(&errors, "playback", &e),
            None,
        )
        .map_err(|e| EngineError::BuildStream {
            kind: "playback",
            name: o.name.clone(),
            reason: crate::error::backend_reason(&e),
        })
}

fn build_stream(
    o: &Opened,
    clip: Arc<[f32]>,
    rate: u32,
    finished: &Arc<AtomicBool>,
    errors: &Arc<Shared>,
) -> Result<Stream, EngineError> {
    let state = PlayState {
        renderer: ClipRenderer::new(clip, rate, o.config.sample_rate)?,
        mono: vec![0.0; STEP],
        channels: usize::from(o.config.channels).max(1),
        finished: Arc::clone(finished),
    };
    let errors = Arc::clone(errors);
    let stream = match o.format {
        SampleFormat::F32 => build_typed::<f32>(o, state, errors),
        SampleFormat::I16 => build_typed::<i16>(o, state, errors),
        SampleFormat::U16 => build_typed::<u16>(o, state, errors),
        _ => Err(unsupported(Direction::Output, o)),
    }?;
    stream.play().map_err(|e| EngineError::PlayStream {
        kind: "playback",
        name: o.name.clone(),
        reason: crate::error::backend_reason(&e),
    })?;
    Ok(stream)
}

/// Plays `samples` (mono, `rate` Hz) once on the output `device` (`None` = system default).
/// Returns when the stream is playing, or with the reason it could not open.
pub fn play_clip(
    device: Option<&str>,
    samples: Arc<[f32]>,
    rate: u32,
) -> Result<PlaybackHandle, EngineError> {
    let device = device.map(str::to_owned);
    let stop = Arc::new(AtomicBool::new(false));
    let finished = Arc::new(AtomicBool::new(false));
    let (ready_tx, ready_rx) = mpsc::channel::<Result<(), EngineError>>();
    let (t_stop, t_finished) = (Arc::clone(&stop), Arc::clone(&finished));
    let thread = std::thread::Builder::new()
        .name("timbre-clip-playback".into())
        .spawn(move || {
            // The stream lives and dies on this thread (cpal::Stream is not Send everywhere).
            let errors = Arc::new(Shared::default());
            let built = open(Role::Listen, device.as_deref())
                .and_then(|o| build_stream(&o, samples, rate, &t_finished, &errors));
            match built {
                Ok(stream) => {
                    let _ = ready_tx.send(Ok(()));
                    while !t_stop.load(Relaxed)
                        && !t_finished.load(Relaxed)
                        && errors.error.lock().is_none()
                    {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    // Let the last block drain out of the device buffer before closing.
                    if !t_stop.load(Relaxed) {
                        std::thread::sleep(Duration::from_millis(120));
                    }
                    drop(stream);
                    t_finished.store(true, Relaxed);
                }
                Err(e) => {
                    t_finished.store(true, Relaxed);
                    let _ = ready_tx.send(Err(e));
                }
            }
        })
        .map_err(|e| EngineError::HostThread(e.to_string()))?;
    match ready_rx.recv() {
        Ok(Ok(())) => Ok(PlaybackHandle {
            stop,
            finished,
            thread: Some(thread),
        }),
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(_) => {
            let _ = thread.join();
            Err(EngineError::HostThread(
                "the playback thread exited during start-up".into(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resample::test_util::spectrum;

    fn sine(hz: f64, rate: u32, n: usize) -> Arc<[f32]> {
        (0..n)
            .map(|i| (2.0 * std::f64::consts::PI * hz * i as f64 / f64::from(rate)).sin() as f32)
            .collect::<Vec<_>>()
            .into()
    }

    fn drain(r: &mut ClipRenderer, step: usize) -> Vec<f32> {
        let mut all = Vec::new();
        let mut buf = vec![0.0f32; step];
        while !r.render(&mut buf) {
            all.extend_from_slice(&buf);
        }
        all.extend_from_slice(&buf);
        all
    }

    #[test]
    fn same_rate_reads_the_clip_then_silence() {
        let clip: Arc<[f32]> = (1..=10).map(|i| i as f32 / 10.0).collect::<Vec<_>>().into();
        let mut r = ClipRenderer::new(Arc::clone(&clip), 48_000, 48_000).unwrap();
        assert_eq!(r.total_frames(), 10);
        let mut a = [9.0f32; 4];
        assert!(!r.render(&mut a));
        assert_eq!(a, [0.1, 0.2, 0.3, 0.4]);
        let mut b = [9.0f32; 4];
        assert!(!r.render(&mut b));
        assert_eq!(b, [0.5, 0.6, 0.7, 0.8]);
        // 2 clip frames left, then padding with silence; finished is reported on that call.
        let mut c = [9.0f32; 4];
        assert!(r.render(&mut c));
        assert_eq!(c, [0.9, 1.0, 0.0, 0.0]);
        let mut d = [9.0f32; 3];
        assert!(r.render(&mut d));
        assert_eq!(d, [0.0; 3]);
    }

    #[test]
    fn block_size_does_not_change_the_output() {
        let clip = sine(440.0, 48_000, 5_000);
        let a = drain(
            &mut ClipRenderer::new(Arc::clone(&clip), 48_000, 48_000).unwrap(),
            7,
        );
        let b = drain(
            &mut ClipRenderer::new(Arc::clone(&clip), 48_000, 48_000).unwrap(),
            1024,
        );
        assert_eq!(&a[..5_000], &b[..5_000]);
        assert_eq!(&a[..5_000], &clip[..]);
    }

    #[test]
    fn resampled_length_and_pitch_follow_the_device_rate() {
        // 48 kHz clip on a 44.1 kHz device: 1 s -> 44 100 frames, 1 kHz stays 1 kHz.
        let clip = sine(1000.0, 48_000, 48_000);
        let mut r = ClipRenderer::new(clip, 48_000, 44_100).unwrap();
        assert_eq!(r.total_frames(), 44_100);
        let out = drain(&mut r, 441);
        assert!(
            out.len() >= 44_100 && out.len() < 44_100 + 441,
            "{}",
            out.len()
        );
        let n = 16_384;
        let spec = spectrum(&out[4_000..4_000 + n]);
        let bin_hz = 44_100.0 / n as f64;
        let peak = spec
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap()
            .0 as f64
            * bin_hz;
        assert!((peak - 1000.0).abs() < 2.0 * bin_hz, "peak at {peak}");
    }

    #[test]
    fn low_rate_clip_is_upsampled_with_unit_gain() {
        let clip = sine(500.0, 16_000, 16_000);
        let mut r = ClipRenderer::new(clip, 16_000, 48_000).unwrap();
        assert_eq!(r.total_frames(), 48_000);
        let out = drain(&mut r, 480);
        let peak = out[10_000..30_000]
            .iter()
            .fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((0.95..1.05).contains(&peak), "peak {peak}");
        // The tail is flushed, not cut: the last frames are quiet but the clip is not truncated.
        assert!(out.len() >= 48_000);
    }

    #[test]
    fn empty_clip_finishes_at_once() {
        let mut r = ClipRenderer::new(Vec::<f32>::new().into(), 48_000, 48_000).unwrap();
        let mut out = [1.0f32; 8];
        assert!(r.render(&mut out));
        assert_eq!(out, [0.0; 8]);
    }
}
