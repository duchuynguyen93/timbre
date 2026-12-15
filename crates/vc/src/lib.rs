//! timbre-vc: thử nghiệm đổi giọng AI (RVC v2) qua onnxruntime. Spike có cổng đo, CHƯA gắn vào app.
//! Xem README.md (ràng buộc sản phẩm: không kèm model giọng, người dùng tự nhập giọng của chính mình).

pub mod mel;
mod pipeline;
pub mod pitch;
pub mod resample;
pub mod sola;
pub mod worker;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

pub use pipeline::{APP_SR, CPU_CLOCK, Layout, StageTimes, VcPipeline};
use worker::{BlockProcessor, Counters, Worker};

#[derive(Debug, thiserror::Error)]
pub enum VcError {
    #[error("cấu hình sai: {0}")]
    Config(String),
    #[error("onnxruntime: {0}")]
    Ort(String),
    #[error("không nạp được model {0}: {1}")]
    Model(String, String),
    #[error("model giọng không đúng chữ ký RVC: {0}")]
    VoiceSignature(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum F0Method {
    /// RMVPE ONNX (chính xác, nặng).
    #[default]
    Rmvpe,
    /// YIN tự viết (nhẹ, kém với giọng nhiễu); bỏ qua đường dẫn f0_model.
    Yin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Provider {
    #[default]
    Cpu,
    /// Cần feature `coreml` (macOS).
    #[cfg(feature = "coreml")]
    CoreMl,
    /// Cần feature `directml` (Windows).
    #[cfg(feature = "directml")]
    DirectMl,
}

#[derive(Clone, Debug)]
pub struct VcOptions {
    /// Số mẫu mới mỗi lần suy luận (bội 20 ms).
    pub block_ms: u32,
    /// Ngữ cảnh quá khứ đưa thêm cho HuBERT/generator (tính toán lặp lại mỗi khối).
    pub left_ctx_ms: u32,
    /// Nhìn trước (cộng thẳng vào độ trễ); bội 20 ms.
    pub right_ctx_ms: u32,
    pub xfade_ms: u32,
    pub search_ms: u32,
    /// Tốc độ lấy mẫu đầu ra của model giọng (40000 hoặc 48000; đọc từ checkpoint RVC).
    pub voice_sr: u32,
    pub speaker_id: i64,
    pub intra_threads: usize,
    pub f0: F0Method,
    pub provider: Provider,
}

impl Default for VcOptions {
    fn default() -> Self {
        Self {
            block_ms: 160,
            left_ctx_ms: 200,
            right_ctx_ms: 0,
            xfade_ms: 20,
            search_ms: 10,
            voice_sr: 40_000,
            speaker_id: 0,
            intra_threads: 4,
            f0: F0Method::Rmvpe,
            provider: Provider::Cpu,
        }
    }
}

struct PipelineProc(VcPipeline, Arc<AtomicU64>);

impl BlockProcessor for PipelineProc {
    fn block_len(&self) -> usize {
        self.0.block_len()
    }
    fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        match self.0.process_block(input) {
            Ok(v) => out.extend(v),
            // Lỗi suy luận không được làm tắt tiếng đột ngột bằng panic: ra im lặng, đếm vào `VcEngine::errors()`.
            Err(_) => {
                self.1.fetch_add(1, Ordering::Relaxed);
                out.extend(std::iter::repeat_n(0.0, input.len()));
            }
        }
    }
}

/// Bộ đổi giọng streaming. `push`/`pull` an toàn gọi từ callback audio (không khoá, không cấp phát);
/// ONNX chạy trên luồng worker riêng.
pub struct VcEngine {
    worker: Worker,
    semitones: Arc<AtomicU32>,
    latency: usize,
    errors: Arc<AtomicU64>,
}

impl VcEngine {
    /// Nạp ba model (chặn cho tới khi xong; gọi ngoài luồng audio).
    pub fn load(
        content_model: &Path,
        f0_model: &Path,
        voice_model: &Path,
        opts: VcOptions,
    ) -> Result<Self, VcError> {
        let semitones = Arc::new(AtomicU32::new(0f32.to_bits()));
        let pipe = VcPipeline::load(
            content_model,
            f0_model,
            voice_model,
            &opts,
            Arc::clone(&semitones),
        )?;
        let latency = pipe.layout.algorithmic_latency();
        let ring = APP_SR as usize * 4;
        let errors = Arc::new(AtomicU64::new(0));
        Ok(Self {
            worker: Worker::spawn(PipelineProc(pipe, Arc::clone(&errors)), ring),
            semitones,
            latency,
            errors,
        })
    }

    /// Đẩy mẫu mic 48 kHz mono; trả số mẫu nhận (phần dư bị bỏ nếu worker chạy không kịp).
    pub fn push(&mut self, samples: &[f32]) -> usize {
        self.worker.push(samples)
    }

    /// Lấy giọng đã đổi; trả số mẫu thực có, người gọi tự điền 0 phần còn lại.
    pub fn pull(&mut self, out: &mut [f32]) -> usize {
        self.worker.pull(out)
    }

    /// Độ trễ thuật toán tối đa (mẫu 48 kHz): chờ đủ khối + lookahead + SOLA. Cộng thêm thời gian tính toán
    /// p95 của một khối để có độ trễ đầu-cuối.
    pub fn latency_samples(&self) -> usize {
        self.latency
    }

    /// Dịch cao độ (bán cung, có thể âm) áp lên f0 trước khi vào generator; hiệu lực từ khối kế tiếp.
    pub fn set_pitch(&self, semitones: f32) {
        self.semitones.store(semitones.to_bits(), Ordering::Relaxed);
    }

    /// Số khối suy luận lỗi (đã thay bằng im lặng).
    pub fn errors(&self) -> u64 {
        self.errors.load(Ordering::Relaxed)
    }

    pub fn counters(&self) -> &Arc<Counters> {
        &self.worker.counters
    }
}
