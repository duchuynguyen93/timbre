//! Giọng: pitch + formant qua Signalsmith Stretch, kèm jitter cao độ.

use crate::params::LatencyMode;
use crate::util::{BlockSmooth, Rng, pole_coef};
use timbre_stretch::Stretch;

/// Khối con tối đa giữa hai lần cập nhật pitch (cũng là kích thước scratch).
pub const CHUNK: usize = 256;

/// Cấu hình Stretch theo chế độ độ trễ (số liệu đo ở `examples/latency_table.rs`).
///
/// latency() của Stretch = block mẫu: Low 30 ms, Balanced 60 ms, Quality 120 ms
/// (chưa tính 20 ms của lọc ồn). Block ngắn hơn 2880 mẫu không phân giải nổi hài
/// của giọng nam ~100 Hz: dịch xuống cao độ bị sai (đo trên giọng `say -v Fred` và
/// xung tổng hợp), nên Balanced không xuống dưới 60 ms.
pub fn make_stretch(mode: LatencyMode) -> Stretch {
    match mode {
        LatencyMode::Low => Stretch::new(1440, 360),
        LatencyMode::Balanced => Stretch::new(2880, 720),
        LatencyMode::Quality => Stretch::preset_default(crate::SAMPLE_RATE as f32),
    }
}

pub struct VoiceStage {
    stretch: Stretch,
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
        let mut stretch = make_stretch(mode);
        stretch.set_transpose_semitones(0.0);
        stretch.set_formant_semitones(0.0);
        Self {
            stretch,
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
        self.stretch.latency()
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

        self.stretch.set_transpose_semitones(pitch + wobble);
        self.stretch.set_formant_semitones(formant);
        self.scratch[..n].copy_from_slice(buf);
        self.stretch.process(&self.scratch[..n], buf);
    }
}
