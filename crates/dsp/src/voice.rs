//! Giọng: pitch + formant, kèm jitter cao độ. Low dùng TD-PSOLA, còn lại Signalsmith Stretch.

use crate::params::LatencyMode;
use crate::psola::Psola;
use crate::util::{BlockSmooth, Rng, pole_coef};
use timbre_stretch::Stretch;

/// Khối con tối đa giữa hai lần cập nhật pitch (cũng là kích thước scratch).
pub const CHUNK: usize = 256;

/// Cấu hình Stretch theo chế độ độ trễ (số liệu đo ở `examples/latency_table.rs`).
///
/// latency() của Stretch = block mẫu: Balanced 60 ms, Quality 120 ms (chưa tính lọc
/// ồn). Block ngắn hơn 2880 mẫu không phân giải nổi hài của giọng nam ~100 Hz: dịch
/// xuống cao độ bị sai (đo trên giọng `say -v Fred` và xung tổng hợp; block 30 ms lệch
/// ~18%), nên Low không dùng Stretch mà dùng PSOLA (`psola.rs`, 25 ms). Hàm này vẫn
/// trả Stretch 30 ms cho Low để bảng đo so sánh.
pub fn make_stretch(mode: LatencyMode) -> Stretch {
    match mode {
        LatencyMode::Low => Stretch::new(1440, 360),
        LatencyMode::Balanced => Stretch::new(2880, 720),
        LatencyMode::Quality => Stretch::preset_default(crate::SAMPLE_RATE as f32),
    }
}

enum Engine {
    Stretch(Box<Stretch>),
    Psola(Box<Psola>),
}

pub struct VoiceStage {
    engine: Engine,
    pitch: BlockSmooth,
    formant: BlockSmooth,
    jitter: BlockSmooth,
    jit_lp: f32,
    /// Số mẫu tích luỹ từ lần cập nhật jitter trước (không phụ thuộc cỡ khối host).
    jit_count: usize,
    jit_coef: f32,
    rng: Rng,
    scratch: Vec<f32>,
}

impl VoiceStage {
    pub fn new(mode: LatencyMode) -> Self {
        let engine = match mode {
            LatencyMode::Low => Engine::Psola(Box::default()),
            _ => {
                let mut stretch = make_stretch(mode);
                stretch.set_transpose_semitones(0.0);
                stretch.set_formant_semitones(0.0);
                Engine::Stretch(Box::new(stretch))
            }
        };
        Self {
            engine,
            pitch: BlockSmooth::new(0.0, 0.02),
            formant: BlockSmooth::new(0.0, 0.02),
            jitter: BlockSmooth::new(0.0, 0.02),
            jit_lp: 0.0,
            jit_count: 0,
            // Lọc thấp ~5 Hz, cập nhật mỗi CHUNK mẫu.
            jit_coef: pole_coef(1.0 / (std::f32::consts::TAU * 5.0), CHUNK as f32),
            rng: Rng::new(0xD1B5_4A32_D192_ED03),
            scratch: vec![0.0; CHUNK],
        }
    }

    pub fn latency(&self) -> usize {
        match &self.engine {
            Engine::Stretch(s) => s.latency(),
            Engine::Psola(p) => p.latency(),
        }
    }

    pub fn set_targets(&mut self, pitch_st: f32, formant_st: f32, jitter: f32) {
        self.pitch.target = pitch_st;
        self.formant.target = formant_st;
        self.jitter.target = jitter;
    }

    /// Xử lý tại chỗ; `buf.len() <= CHUNK`.
    pub fn process(&mut self, buf: &mut [f32]) {
        let n = buf.len();
        debug_assert!(n <= CHUNK);
        if n == 0 {
            return;
        }
        let pitch = self.pitch.step(n);
        let formant = self.formant.step(n);
        let jitter = self.jitter.step(n);
        // Random walk lọc thấp, biên ~ ±0.6·jitter bán cung.
        self.jit_count += n;
        while self.jit_count >= CHUNK {
            self.jit_count -= CHUNK;
            self.jit_lp += self.jit_coef * (self.rng.next_f32() - self.jit_lp);
        }
        let wobble = (self.jit_lp * 5.0).clamp(-1.0, 1.0) * 0.6 * jitter;

        match &mut self.engine {
            Engine::Stretch(stretch) => {
                stretch.set_transpose_semitones(pitch + wobble);
                stretch.set_formant_semitones(formant);
                self.scratch[..n].copy_from_slice(buf);
                stretch.process(&self.scratch[..n], buf);
            }
            Engine::Psola(p) => {
                p.set(pitch + wobble, formant);
                p.process(buf);
            }
        }
    }
}
