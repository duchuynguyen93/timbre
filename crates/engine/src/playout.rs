//! Playback side: ring (48 kHz mono) -> drift compensation -> device-rate mono.
//! No cpal in here. Real-time safe after construction.
//!
//! Behaviour of the ring read:
//! - *Priming*: output silence until the ring holds `target` frames (start-up and after an
//!   underrun). Start-up priming is not an xrun.
//! - *Running*: the fill is low-passed and drives the read ratio (`1 ± 0.5 %`). If the ring runs
//!   dry the rest of the callback is silent, one xrun is counted and the state goes back to
//!   priming, so playback resumes cleanly instead of stuttering. If the fill exceeds 3x target the
//!   excess is discarded at once.

use crate::drift::{DriftController, FracReader, Source};
use crate::error::EngineError;
use crate::resample::PullResampler;
use crate::{ENGINE_RATE, OVERFLOW_FACTOR};

/// What happened during one [`Playout::render`] call.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RenderEvents {
    /// The ring ran dry in this call.
    pub xrun: bool,
    /// Samples thrown away because the ring was over-full.
    pub discarded: usize,
}

pub struct Playout<S: Source> {
    src: S,
    ctrl: DriftController,
    reader: FracReader,
    resampler: Option<PullResampler>,
    device_rate: f64,
    target: usize,
    running: bool,
    last_fill: usize,
}

impl<S: Source> Playout<S> {
    /// `target_frames`: desired ring fill in 48 kHz frames.
    pub fn new(src: S, device_rate: u32, target_frames: usize) -> Result<Self, EngineError> {
        let resampler = if device_rate == ENGINE_RATE {
            None
        } else {
            Some(PullResampler::new(ENGINE_RATE, device_rate)?)
        };
        Ok(Self {
            src,
            ctrl: DriftController::new(target_frames),
            reader: FracReader::new(),
            resampler,
            device_rate: f64::from(device_rate),
            target: target_frames.max(1),
            running: false,
            last_fill: 0,
        })
    }

    /// Ring fill (48 kHz frames) seen at the start of the last `render`.
    pub fn last_fill(&self) -> usize {
        self.last_fill
    }

    pub fn smoothed_fill(&self) -> f64 {
        self.ctrl.smoothed_fill()
    }

    pub fn ratio(&self) -> f64 {
        self.ctrl.ratio()
    }

    /// Group delay of the device-rate resampler, in device frames.
    pub fn resampler_delay_frames(&self) -> usize {
        self.resampler
            .as_ref()
            .map_or(0, PullResampler::delay_frames)
    }

    /// Fills `out` (mono, device rate).
    pub fn render(&mut self, out: &mut [f32]) -> RenderEvents {
        let mut events = RenderEvents::default();
        let mut fill = self.src.available();
        self.last_fill = fill;

        if !self.running {
            if fill < self.target {
                out.fill(0.0);
                return events;
            }
            self.running = true;
            self.reader.reset();
            if let Some(r) = &mut self.resampler {
                r.reset();
            }
            self.ctrl.reset(fill);
        }

        if fill > OVERFLOW_FACTOR * self.target {
            events.discarded = self.src.discard(fill - self.target);
            fill = self.src.available();
            self.ctrl.resync(fill);
        }

        let ratio = self.ctrl.update(fill, out.len() as f64 / self.device_rate);
        let complete = match &mut self.resampler {
            None => {
                let mut ok = true;
                for i in 0..out.len() {
                    match self.reader.next(ratio, &mut self.src) {
                        Some(v) => out[i] = v,
                        None => {
                            out[i..].fill(0.0);
                            ok = false;
                            break;
                        }
                    }
                }
                ok
            }
            Some(rs) => {
                let (reader, src) = (&mut self.reader, &mut self.src);
                rs.render(out, |dst| {
                    for d in dst.iter_mut() {
                        match reader.next(ratio, src) {
                            Some(v) => *d = v,
                            None => return false,
                        }
                    }
                    true
                })
            }
        };
        if !complete {
            events.xrun = true;
            self.running = false;
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::CaptureChain;
    use crate::shared::Shared;
    use crate::{MAX_BLOCK, Processor};
    use rtrb::{Consumer, RingBuffer};
    use std::sync::Arc;
    use std::sync::atomic::Ordering::Relaxed;

    struct Passthrough;
    impl Processor for Passthrough {
        type Command = ();
        fn process(&mut self, buf: &mut [f32]) {
            assert!(buf.len() <= MAX_BLOCK);
        }
        fn command(&mut self, _: ()) {}
        fn set_source_rate(&mut self, _hz: u32) {}
        fn latency_samples(&self) -> usize {
            0
        }
    }

    struct Sim {
        fill_min: usize,
        fill_max: usize,
        xruns: u64,
        dropped: u64,
        discarded: usize,
        /// Mean ratio over the last 60 s.
        late_ratio: f64,
        /// Largest distance of the ratio from `expect` after the first 5 s.
        ratio_dev: f64,
        smooth_end: f64,
    }

    /// Runs the real capture chain and playout over two independent clocks. `in_rate` / `out_rate`
    /// are the true clock rates, `in_nominal` / `out_nominal` what the devices claim.
    #[expect(
        clippy::too_many_arguments,
        reason = "mô phỏng trong test, tham số phẳng cho dễ đọc"
    )]
    fn simulate(
        in_nominal: u32,
        in_rate: f64,
        in_cb: usize,
        out_nominal: u32,
        out_rate: f64,
        out_cb: usize,
        target_ms: f64,
        seconds: f64,
        expect_ratio: f64,
    ) -> Sim {
        let target = (target_ms * 48.0) as usize;
        let cap = (3 * target + 8192).max(4 * target);
        let (cmd_p, cmd_c) = RingBuffer::<()>::new(4);
        let _keep = cmd_p;
        let (prod, cons): (_, Consumer<f32>) = RingBuffer::new(cap);
        let shared = Arc::new(Shared::default());
        let mut chain = CaptureChain::new(
            1,
            in_nominal,
            Passthrough,
            cmd_c,
            vec![prod],
            Arc::clone(&shared),
        )
        .unwrap();
        let mut playout = Playout::new(cons, out_nominal, target).unwrap();

        let in_buf: Vec<f32> = (0..in_cb).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
        let mut out_buf = vec![0.0f32; out_cb];

        let (mut k_in, mut k_out) = (0u64, 0u64);
        let out_start = 0.0123;
        let mut sim = Sim {
            fill_min: usize::MAX,
            fill_max: 0,
            xruns: 0,
            dropped: 0,
            discarded: 0,
            late_ratio: 1.0,
            ratio_dev: 0.0,
            smooth_end: 0.0,
        };
        let (mut late_sum, mut late_n) = (0.0, 0u64);
        loop {
            let t_in = k_in as f64 * in_cb as f64 / in_rate;
            let t_out = out_start + k_out as f64 * out_cb as f64 / out_rate;
            let t = t_in.min(t_out);
            if t >= seconds {
                break;
            }
            if t_in <= t_out {
                chain.push(&in_buf);
                k_in += 1;
            } else {
                let ev = playout.render(&mut out_buf);
                k_out += 1;
                if ev.xrun {
                    sim.xruns += 1;
                }
                sim.discarded += ev.discarded;
                if t_out > 5.0 {
                    sim.fill_min = sim.fill_min.min(playout.last_fill());
                    sim.fill_max = sim.fill_max.max(playout.last_fill());
                    sim.ratio_dev = sim.ratio_dev.max((playout.ratio() - expect_ratio).abs());
                    if t_out > seconds - 60.0 {
                        late_sum += playout.ratio();
                        late_n += 1;
                    }
                }
            }
        }
        sim.dropped = shared.dropped.load(Relaxed);
        sim.late_ratio = late_sum / late_n.max(1) as f64;
        sim.smooth_end = playout.smoothed_fill();
        sim
    }

    fn check(sim: &Sim, target_ms: f64, expect_ratio: f64, ratio_tol: f64) {
        let target = target_ms * 48.0;
        println!(
            "fill min {} max {} (target {target}), smooth end {:.0}, xruns {}, dropped {}, \
             discarded {}, late ratio {:.6} (expect {expect_ratio:.6}), max dev {:.2e}",
            sim.fill_min,
            sim.fill_max,
            sim.smooth_end,
            sim.xruns,
            sim.dropped,
            sim.discarded,
            sim.late_ratio,
            sim.ratio_dev
        );
        assert!(
            sim.fill_min as f64 >= target * 0.5,
            "fill_min {}",
            sim.fill_min
        );
        assert!(
            sim.fill_max as f64 <= target * 1.5,
            "fill_max {}",
            sim.fill_max
        );
        assert_eq!(sim.xruns, 0);
        assert_eq!(sim.dropped, 0);
        assert_eq!(sim.discarded, 0);
        // The loop learns the clock offset...
        assert!(
            (sim.late_ratio - expect_ratio).abs() < ratio_tol,
            "ratio {} vs {expect_ratio}",
            sim.late_ratio
        );
        // ...and never swings anywhere near the +-0.5 % limit (that would be audible wobble).
        assert!(sim.ratio_dev < 2.5e-3, "max deviation {}", sim.ratio_dev);
    }

    #[test]
    fn drift_playback_faster_10_minutes() {
        // Device clock 48010 Hz reads more per second than the mic delivers -> ratio < 1.
        let sim = simulate(
            48_000,
            48_000.0,
            480,
            48_000,
            48_010.0,
            441,
            60.0,
            600.0,
            48_000.0 / 48_010.0,
        );
        check(&sim, 60.0, 48_000.0 / 48_010.0, 5e-5);
    }

    #[test]
    fn drift_playback_slower_10_minutes() {
        let sim = simulate(
            48_000,
            48_000.0,
            480,
            48_000,
            47_990.0,
            512,
            60.0,
            600.0,
            48_000.0 / 47_990.0,
        );
        check(&sim, 60.0, 48_000.0 / 47_990.0, 5e-5);
    }

    #[test]
    fn drift_with_short_target() {
        let sim = simulate(
            48_000,
            48_000.0,
            480,
            48_000,
            48_010.0,
            441,
            40.0,
            120.0,
            48_000.0 / 48_010.0,
        );
        check(&sim, 40.0, 48_000.0 / 48_010.0, 5e-5);
    }

    #[test]
    fn drift_through_both_resamplers() {
        // 44.1 kHz mic (exact) into a "44.1 kHz" device whose clock really runs 0.03 % fast.
        let out_rate = 44_100.0 * (1.0 + 3e-4);
        let expect = 1.0 / (1.0 + 3e-4);
        let sim = simulate(
            44_100, 44_100.0, 441, 44_100, out_rate, 441, 60.0, 240.0, expect,
        );
        // Equal callback sizes on both sides turn the fill measurement into a +-240 frame step that
        // slides slowly with the clock offset, so the learned ratio wobbles more here.
        check(&sim, 60.0, expect, 3e-4);
    }

    #[test]
    fn underrun_counts_one_xrun_then_recovers() {
        let target = 2400;
        let (mut prod, cons) = RingBuffer::<f32>::new(20_000);
        let mut p = Playout::new(cons, 48_000, target).unwrap();
        let mut out = vec![0.0f32; 480];
        // Priming: silence, no xrun.
        for _ in 0..3 {
            assert_eq!(p.render(&mut out), RenderEvents::default());
        }
        for _ in 0..(target + 480) {
            prod.push(0.25).unwrap();
        }
        let mut xruns = 0;
        // Ring holds ~5 callbacks, then goes dry; keep calling without feeding.
        for _ in 0..30 {
            if p.render(&mut out).xrun {
                xruns += 1;
            }
        }
        assert_eq!(xruns, 1);
        // Refill and it plays again (after priming to target).
        for _ in 0..(target + 480) {
            prod.push(0.25).unwrap();
        }
        p.render(&mut out);
        assert!(out.iter().any(|&v| v != 0.0));
    }

    #[test]
    fn overflow_jumps_back_to_target() {
        let target = 1000;
        let (mut prod, cons) = RingBuffer::<f32>::new(10_000);
        let mut p = Playout::new(cons, 48_000, target).unwrap();
        let mut out = vec![0.0f32; 100];
        for _ in 0..target {
            prod.push(0.1).unwrap();
        }
        p.render(&mut out); // starts running
        for _ in 0..4000 {
            prod.push(0.1).unwrap();
        }
        let ev = p.render(&mut out);
        assert!(ev.discarded >= 3000, "{ev:?}");
        assert!(p.smoothed_fill() < 1500.0);
    }
}
