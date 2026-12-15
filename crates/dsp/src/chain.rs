//! VoiceChain: toàn bộ chuỗi xử lý giọng, 48 kHz mono.

use crate::bandwidth::BandwidthDetector;
use crate::biquad::{Biquad, Coef};
use crate::calibration::Calibrator;
use crate::character::{Character, CharacterParams};
use crate::clearmic::{ClearMic, NO_BWE_HZ};
use crate::denoise::{self, Denoiser};
use crate::dynamics::Dynamics;
use crate::eq3::Eq3;
use crate::params::{BandSource, ChainParams, DenoiseEngine, LatencyMode};
use crate::reverb::Reverb;
use crate::status::{CalibrationShared, ChainStatus};
use crate::strong::{self, StrongDenoiser};
use crate::util::{Delay, SR, Smooth, db_to_lin};
use crate::voice::{CHUNK, VoiceStage};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

/// Biên độ tối đa vào chuỗi sau gain (16× toàn thang).
const MAX_IN: f32 = 16.0;

/// Trọng số wet của Strong theo `denoise_mix`: mức giảm ồn tối đa 0..40 dB
/// (tương đương atten_lim của DeepFilterNet), wet = 1 - 10^(-dB/20); mix = 1 là không giới hạn.
fn strong_weight(mix: f32) -> f32 {
    if mix >= 0.999 {
        1.0
    } else {
        1.0 - db_to_lin(-40.0 * mix)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChainCommand {
    SetParams(ChainParams),
    SetBypass(bool),
    /// Đo phổ giọng trong `seconds` giây (chỉ tính khung có tiếng).
    StartCalibration {
        seconds: f32,
    },
    CancelCalibration,
}

pub struct VoiceChain {
    params: ChainParams,
    source_rate: u32,
    latency: usize,

    in_gain: Smooth,
    hp: Biquad,
    /// RNNoise: lọc ồn ở engine Light; ở Strong chỉ để lấy VAD (rất nhẹ).
    denoiser: Denoiser,
    engine: DenoiseEngine,
    strong: Option<StrongDenoiser>,
    /// Số mẫu còn phải chờ sau khi bật Strong trước khi trộn bản đã lọc vào.
    strong_hold: usize,
    strong_wanted: bool,
    dn_mix: Smooth,
    bandwidth: BandwidthDetector,
    calibrator: Calibrator,
    clear: ClearMic,
    voice: VoiceStage,
    character: Character,
    eq3: Eq3,
    reverb: Reverb,
    dynamics: Dynamics,

    bypass_delay: Delay,
    /// Trọng số bypass 0..1 và đích; chuyển tuyến tính 20 ms để về đúng 0/1.
    bypass_w: f32,
    bypass_to: f32,
    dry: Vec<f32>,
    flip: f32,

    status: Arc<ChainStatus>,
    calibration: Arc<CalibrationShared>,
}

impl VoiceChain {
    /// Chain với bộ lọc ồn Light (RNNoise).
    pub fn new(mode: LatencyMode) -> Self {
        Self::with_denoise(mode, DenoiseEngine::Light)
    }

    /// Chain cho thời gian thực. `Strong` chạy DeepFilterNet trên luồng nền riêng
    /// (độ trễ lớn hơn Light, xem `latency_samples`); dựng mất vài trăm ms nên đừng
    /// gọi trên luồng audio/UI.
    pub fn with_denoise(mode: LatencyMode, engine: DenoiseEngine) -> Self {
        Self::build(mode, engine, false)
    }

    /// Như `with_denoise` nhưng Strong chạy model ngay trong `process` (cấp phát, KHÔNG
    /// dùng cho audio thật): tất định, không luồng nền; dành cho render và test.
    pub fn with_denoise_offline(mode: LatencyMode, engine: DenoiseEngine) -> Self {
        Self::build(mode, engine, true)
    }

    fn build(mode: LatencyMode, engine: DenoiseEngine, offline: bool) -> Self {
        let voice = VoiceStage::new(mode);
        let strong = match engine {
            DenoiseEngine::Light => None,
            DenoiseEngine::Strong => Some(StrongDenoiser::new(offline)),
        };
        let denoise_latency = strong.as_ref().map_or(denoise::LATENCY, |s| s.latency());
        let latency = denoise_latency + voice.latency();
        let params = ChainParams::default();
        let mut c = Self {
            params,
            source_rate: crate::SAMPLE_RATE,
            latency,
            in_gain: Smooth::new(1.0, 0.02),
            hp: Biquad::new(Coef::highpass(70.0, std::f32::consts::FRAC_1_SQRT_2)),
            denoiser: Denoiser::new(),
            engine,
            strong,
            strong_hold: 0,
            strong_wanted: false,
            dn_mix: Smooth::new(0.0, 0.02),
            bandwidth: BandwidthDetector::new(),
            calibrator: Calibrator::new(),
            clear: ClearMic::new(),
            voice,
            character: Character::new(),
            eq3: Eq3::new(),
            reverb: Reverb::new(),
            dynamics: Dynamics::new(),
            bypass_delay: Delay::new(latency),
            bypass_w: 0.0,
            bypass_to: 0.0,
            dry: vec![0.0; CHUNK],
            flip: 1e-15,
            status: Arc::new(ChainStatus::default()),
            calibration: Arc::new(CalibrationShared::default()),
        };
        // Áp tham số ban đầu ngay, không làm mượt từ giá trị khác.
        c.apply(CHUNK);
        c.warm_up();
        c
    }

    /// Chạy vài khung im lặng để thư viện làm xong khởi tạo lười, sau đó `process`
    /// không cấp phát. nnnoiseless (qua easyfft) cấp scratch FFT theo *từng luồng* ở
    /// lần gọi đầu, nên nếu chain được chuyển sang luồng audio khác luồng tạo ra nó,
    /// hãy gọi `warm_up()` một lần trên luồng audio trước khi bắt đầu stream.
    /// Chỉ gọi khi chưa có âm thanh thật (nó chèn 30 ms im lặng vào chuỗi).
    pub fn warm_up(&mut self) {
        if let Some(s) = &self.strong {
            // DeepFilterNet được làm nóng ngay trên luồng nền lúc dựng; chỉ chờ xong.
            s.wait_ready();
        }
        let mut silence = [0.0f32; denoise::FRAME * 3];
        self.process(&mut silence);
    }

    /// Sample rate gốc của mic (để biết băng thông tối đa).
    pub fn set_source_rate(&mut self, hz: u32) {
        self.source_rate = hz.max(1);
    }

    pub fn command(&mut self, c: ChainCommand) {
        match c {
            ChainCommand::SetParams(p) => self.params = p.clamped(),
            ChainCommand::SetBypass(b) => self.bypass_to = if b { 1.0 } else { 0.0 },
            ChainCommand::StartCalibration { seconds } => {
                self.calibrator.start(seconds, &self.calibration);
            }
            ChainCommand::CancelCalibration => self.calibrator.cancel(&self.calibration),
        }
    }

    pub fn denoise_engine(&self) -> DenoiseEngine {
        self.engine
    }

    /// Tổng độ trễ (mẫu), gồm lọc ồn (theo engine) và tầng giọng.
    pub fn latency_samples(&self) -> usize {
        self.latency
    }

    pub fn status(&self) -> Arc<ChainStatus> {
        Arc::clone(&self.status)
    }

    pub fn calibration(&self) -> Arc<CalibrationShared> {
        Arc::clone(&self.calibration)
    }

    /// Tần số cắt BWE hiện dùng; 0 = không BWE.
    fn cutoff(&self) -> f32 {
        let c = &self.params.clear;
        let fc = match c.source {
            BandSource::Narrow4k => 3800.0,
            BandSource::Wide8k => 7600.0,
            BandSource::Full => 0.0,
            BandSource::Auto => {
                let nyq = self.source_rate as f32 * 0.5 * 0.95;
                let d = self.bandwidth.cutoff_hz();
                if d > 0.0 { nyq.min(d) } else { nyq }
            }
        };
        if fc >= NO_BWE_HZ {
            0.0
        } else if fc > 0.0 {
            fc.max(1500.0)
        } else {
            0.0
        }
    }

    /// Đẩy tham số hiện tại vào các tầng cho khối `n` mẫu.
    fn apply(&mut self, n: usize) {
        let p = self.params;
        self.in_gain.set(db_to_lin(p.input_gain_db));
        let dn_target = match &mut self.strong {
            None => {
                if p.denoise {
                    p.denoise_mix
                } else {
                    0.0
                }
            }
            Some(s) => {
                s.set_active(p.denoise);
                if p.denoise && !self.strong_wanted {
                    self.strong_hold = s.latency() + strong::WARM_SAMPLES;
                }
                self.strong_wanted = p.denoise;
                self.strong_hold = self.strong_hold.saturating_sub(n);
                if p.denoise && self.strong_hold == 0 {
                    strong_weight(p.denoise_mix)
                } else {
                    0.0
                }
            }
        };
        self.dn_mix.set(dn_target);
        let fc = self.cutoff();
        self.status
            .effective_cutoff_hz
            .store(if p.clear.enabled { fc } else { 0.0 });
        self.clear.update(&p.clear, fc, n);
        self.voice
            .set_targets(p.pitch_semitones, p.formant_semitones, p.jitter);
        self.character.set(&CharacterParams {
            tremolo_rate_hz: p.tremolo_rate_hz,
            tremolo_depth: p.tremolo_depth,
            breath: p.breath,
            robot_mix: p.robot_mix,
            robot_freq_hz: p.robot_freq_hz,
            drive: p.drive,
            walkie: p.walkie,
        });
        self.eq3
            .update(p.eq_low_db, p.eq_mid_db, p.eq_mid_hz, p.eq_high_db, n);
        self.reverb.set(p.reverb_mix, p.reverb_size, n);
        self.dynamics.set(p.compress, p.output_gain_db);
    }

    /// Xử lý tại chỗ, mọi độ dài khối; không cấp phát, không khoá.
    pub fn process(&mut self, buf: &mut [f32]) {
        for chunk in buf.chunks_mut(CHUNK) {
            self.process_chunk(chunk);
        }
    }

    fn process_chunk(&mut self, buf: &mut [f32]) {
        let n = buf.len();
        self.apply(n);

        // 1-3: bản gốc trễ cho bypass, gain vào + HP 70 Hz, lọc ồn + mix dry/wet.
        for (i, s) in buf.iter_mut().enumerate() {
            let raw = if s.is_finite() { *s } else { 0.0 };
            self.dry[i] = self.bypass_delay.process(raw);
            self.flip = -self.flip; // chống denormal
            let x = self.hp.process(raw * self.in_gain.next() + self.flip);
            // Kẹp trước lọc ồn: biên độ khổng lồ làm nnnoiseless ra NaN.
            *s = x.clamp(-MAX_IN, MAX_IN);
        }
        let voiced = self.denoiser.vad() > 0.5;
        self.bandwidth.push(buf, voiced);
        self.status
            .detected_cutoff_hz
            .store(self.bandwidth.cutoff_hz());
        match &mut self.strong {
            None => {
                for s in buf.iter_mut() {
                    let (wet, dry) = self.denoiser.process(*s);
                    *s = dry + self.dn_mix.next() * (wet - dry);
                }
            }
            Some(strong) => {
                for s in buf.iter_mut() {
                    // RNNoise chỉ chạy để có VAD; đầu ra của nó bỏ đi.
                    self.denoiser.process(*s);
                    let (wet, dry) = strong.process(*s);
                    *s = dry + self.dn_mix.next() * (wet - dry);
                }
                self.status
                    .denoise_underruns
                    .store(strong.underruns(), Relaxed);
            }
        }
        let vad = self.denoiser.vad();
        self.status.voice_activity.store(vad);

        let fc = self.cutoff();
        self.calibrator.process(buf, vad, fc, &self.calibration);

        // 3: Clear Mic; 4: giọng; 5: chất giọng; 6: EQ; 7: vang; 8: nén + ra.
        self.clear.process(buf);
        self.voice.process(buf);
        self.character.process(buf);
        self.eq3.process(buf);
        self.reverb.process(buf);
        self.dynamics.process(buf);

        // Bypass A/B: trộn mượt giữa bản xử lý và bản gốc trễ cùng độ trễ.
        for (s, &d) in buf.iter_mut().zip(&self.dry) {
            let step = 1.0 / (0.02 * SR);
            if self.bypass_w < self.bypass_to {
                self.bypass_w = (self.bypass_w + step).min(self.bypass_to);
            } else if self.bypass_w > self.bypass_to {
                self.bypass_w = (self.bypass_w - step).max(self.bypass_to);
            }
            let w = self.bypass_w;
            *s = if w >= 1.0 {
                d
            } else if w <= 0.0 {
                *s
            } else {
                *s + w * (d - *s)
            };
        }
    }
}
