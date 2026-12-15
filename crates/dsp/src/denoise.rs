//! Lọc ồn nnnoiseless qua FIFO 480 mẫu. Luôn chạy để độ trễ cố định.

use crate::util::Delay;
use nnnoiseless::DenoiseState;

pub const FRAME: usize = DenoiseState::FRAME_SIZE;
/// Độ trễ cố định tính bằng mẫu: nnnoiseless xuất khung k-1 khi khung k đủ,
/// nên một khung FIFO + một khung nội tại.
pub const LATENCY: usize = 2 * FRAME;

const I16: f32 = 32768.0;

pub struct Denoiser {
    state: Box<DenoiseState<'static>>,
    inbuf: [f32; FRAME],
    outbuf: [f32; FRAME],
    tmp: [f32; FRAME],
    pos: usize,
    dry: Delay,
    vad: f32,
}

impl Denoiser {
    pub fn new() -> Self {
        Self {
            state: DenoiseState::new(),
            inbuf: [0.0; FRAME],
            outbuf: [0.0; FRAME],
            tmp: [0.0; FRAME],
            pos: 0,
            dry: Delay::new(LATENCY),
            vad: 0.0,
        }
    }

    /// Xác suất tiếng nói của khung gần nhất.
    #[inline]
    pub fn vad(&self) -> f32 {
        self.vad
    }

    /// Một mẫu vào; trả (mẫu sạch, mẫu gốc đã trễ cùng độ trễ).
    #[inline]
    pub fn process(&mut self, x: f32) -> (f32, f32) {
        let wet = self.outbuf[self.pos];
        self.inbuf[self.pos] = x.clamp(-2.0, 2.0) * I16;
        self.pos += 1;
        if self.pos == FRAME {
            self.pos = 0;
            self.vad = self.state.process_frame(&mut self.tmp, &self.inbuf);
            for (o, t) in self.outbuf.iter_mut().zip(&self.tmp) {
                let v = *t * (1.0 / I16);
                *o = if v.is_finite() { v } else { 0.0 };
            }
        }
        (wet, self.dry.process(x))
    }
}
