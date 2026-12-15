//! Đường ống RVC v2 một khối: 48 kHz → 16 kHz → ContentVec → f0 → generator → 48 kHz → SOLA.
//! Kích thước tensor cố định theo cấu hình (DirectML cần điều này).

use parking_lot::Mutex;
use std::borrow::Cow;
use std::fmt::Display;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use ort::environment::Environment;
use ort::session::{Session, SessionInputValue, builder::GraphOptimizationLevel};
use ort::value::Tensor;

use crate::mel::{self, MelFrontEnd};
use crate::pitch;
use crate::resample::resample;
use crate::sola::Sola;
use crate::{F0Method, Provider, VcError, VcOptions};

/// Tốc độ lấy mẫu của app (cả vào lẫn ra).
pub const APP_SR: u32 = 48_000;
/// Bước khung nội dung/f0/generator của RVC: 100 Hz.
const FRAME_RATE: u32 = 100;
/// Mẫu 48 kHz mỗi bước 20 ms của HuBERT (1 khung HuBERT = 2 khung 100 Hz).
const STEP48: usize = 960;
/// HuBERT mất 400 mẫu 16 kHz cho khung đầu; đệm thêm để số khung ra phủ hết cửa sổ.
const HUBERT_PAD16: usize = 400;

/// ort chỉ cho một Environment mỗi tiến trình.
#[expect(clippy::expect_used, reason = "ngay trên đây g vừa được gán Some")]
fn shared_env() -> Result<Environment, VcError> {
    static ENV: Mutex<Option<Environment>> = Mutex::new(None);
    let mut g = ENV.lock();
    if g.is_none() {
        *g = Some(
            ort::init()
                .with_name("timbre-vc")
                .build()
                .map_err(ort_err)?,
        );
    }
    Ok(g.as_ref().expect("vừa tạo").clone())
}

/// Đo bằng thời gian CPU của luồng gọi thay vì đồng hồ treo tường (bench trên máy đang tải nặng).
/// Chỉ có nghĩa khi `intra_threads == 1` (ORT chạy trên luồng gọi).
pub static CPU_CLOCK: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy)]
struct Stamp(f64);

fn stamp() -> Stamp {
    #[cfg(unix)]
    if CPU_CLOCK.load(Ordering::Relaxed) {
        let mut ts = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: ts hợp lệ; CLOCK_THREAD_CPUTIME_ID có trên Linux/macOS.
        unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
        return Stamp(ts.tv_sec as f64 * 1e6 + ts.tv_nsec as f64 / 1e3);
    }
    static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    Stamp(T0.get_or_init(Instant::now).elapsed().as_secs_f64() * 1e6)
}

fn ort_err<E: Display>(e: E) -> VcError {
    VcError::Ort(e.to_string())
}

/// Bố cục cửa sổ (đơn vị mẫu 48 kHz).
#[derive(Debug, Clone, Copy)]
pub struct Layout {
    pub block: usize,
    pub xfade: usize,
    pub search: usize,
    pub right: usize,
    /// Cả cửa sổ đưa vào model = ngữ cảnh trái + block + xfade + search + right (làm tròn lên bội 20 ms).
    pub window: usize,
}

impl Layout {
    pub fn new(o: &VcOptions) -> Result<Self, VcError> {
        let ms = |v: u32| v as usize * (APP_SR as usize / 1000);
        let (block, right) = (ms(o.block_ms), ms(o.right_ctx_ms));
        if block == 0 || block % STEP48 != 0 || right % STEP48 != 0 {
            return Err(VcError::Config(
                "block_ms và right_ctx_ms phải là bội của 20 ms".into(),
            ));
        }
        let (xfade, search) = (ms(o.xfade_ms), ms(o.search_ms));
        if xfade == 0 || xfade > block {
            return Err(VcError::Config("xfade_ms phải trong (0, block_ms]".into()));
        }
        let raw = ms(o.left_ctx_ms) + block + xfade + search + right;
        let window = raw.div_ceil(STEP48) * STEP48;
        Ok(Self {
            block,
            xfade,
            search,
            right,
            window,
        })
    }

    /// Độ trễ thuật toán tối đa (mẫu 48 kHz): chờ đủ khối + lookahead + phần giữ lại của SOLA, chưa tính tính toán.
    pub fn algorithmic_latency(&self) -> usize {
        self.block + self.right + self.xfade + self.search
    }
}

/// Thời gian từng tầng của MỘT khối (µs).
#[derive(Debug, Default, Clone, Copy)]
pub struct StageTimes {
    pub resample_in: f64,
    pub content: f64,
    pub f0: f64,
    pub voice: f64,
    pub resample_out: f64,
    pub sola: f64,
    pub total: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum VoiceIn {
    Feats,
    PLen,
    Pitch,
    PitchF,
    Sid,
    Rnd,
}

fn classify(name: &str, idx: usize) -> VoiceIn {
    let n = name.to_ascii_lowercase();
    if n.contains("pitchf") {
        VoiceIn::PitchF
    } else if n.contains("pitch") {
        VoiceIn::Pitch
    } else if n.contains("len") {
        VoiceIn::PLen
    } else if n.contains("feats") || n.contains("phone") {
        VoiceIn::Feats
    } else if n == "sid" || n == "ds" || n.contains("speaker") {
        VoiceIn::Sid
    } else if n.contains("rnd") {
        VoiceIn::Rnd
    } else {
        [
            VoiceIn::Feats,
            VoiceIn::PLen,
            VoiceIn::Pitch,
            VoiceIn::PitchF,
            VoiceIn::Sid,
            VoiceIn::Rnd,
        ][idx.min(5)]
    }
}

struct Rng(u64);
impl Rng {
    fn next_u32(&mut self) -> u32 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as u32
    }
    fn uniform(&mut self) -> f32 {
        (self.next_u32() as f32 + 1.0) / (u32::MAX as f32 + 2.0)
    }
    fn normal(&mut self) -> f32 {
        let (u1, u2) = (self.uniform(), self.uniform());
        (-2.0 * u1.ln()).sqrt() * (2.0 * std::f32::consts::PI * u2).cos()
    }
}

pub struct VcPipeline {
    _env: Environment,
    content: Session,
    content_in: String,
    content_out: String,
    rmvpe: Option<Session>,
    rmvpe_in: String,
    voice: Session,
    voice_map: Vec<(String, VoiceIn)>,
    mel: MelFrontEnd,
    pub layout: Layout,
    opts: VcOptions,
    sola: Sola,
    window: Vec<f32>,
    semitones: Arc<AtomicU32>,
    rng: Rng,
    pub last: StageTimes,
}

fn build_session(env: &Environment, path: &Path, o: &VcOptions) -> Result<Session, VcError> {
    let mut b = Session::builder(env)
        .map_err(ort_err)?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(ort_err)?
        .with_intra_threads(o.intra_threads)
        .map_err(ort_err)?
        .with_inter_threads(1)
        .map_err(ort_err)?;
    match o.provider {
        Provider::Cpu => {}
        #[cfg(feature = "coreml")]
        Provider::CoreMl => {
            b = b
                .with_execution_providers([ort::ep::CoreML::default().build()])
                .map_err(ort_err)?;
        }
        #[cfg(feature = "directml")]
        Provider::DirectMl => {
            b = b
                .with_execution_providers([ort::ep::DirectML::default().build()])
                .map_err(ort_err)?;
        }
    }
    b.commit_from_file(path)
        .map_err(|e| VcError::Model(path.display().to_string(), e.to_string()))
}

impl VcPipeline {
    pub fn load(
        content_model: &Path,
        f0_model: &Path,
        voice_model: &Path,
        opts: &VcOptions,
        semitones: Arc<AtomicU32>,
    ) -> Result<Self, VcError> {
        let layout = Layout::new(opts)?;
        let env = shared_env()?;
        let content = build_session(&env, content_model, opts)?;
        let content_in = content
            .inputs()
            .first()
            .ok_or_else(|| VcError::Config("ContentVec không có input".into()))?
            .name()
            .to_string();
        let content_out = content
            .outputs()
            .iter()
            .find(|o| o.name() == "unit12")
            .or_else(|| content.outputs().first())
            .ok_or_else(|| VcError::Config("ContentVec không có output".into()))?
            .name()
            .to_string();
        let (rmvpe, rmvpe_in) = match opts.f0 {
            F0Method::Rmvpe => {
                let s = build_session(&env, f0_model, opts)?;
                let n = s
                    .inputs()
                    .first()
                    .ok_or_else(|| VcError::Config("RMVPE không có input".into()))?
                    .name()
                    .to_string();
                (Some(s), n)
            }
            F0Method::Yin => (None, String::new()),
        };
        let voice = build_session(&env, voice_model, opts)?;
        let voice_map: Vec<(String, VoiceIn)> = voice
            .inputs()
            .iter()
            .enumerate()
            .map(|(i, o)| (o.name().to_string(), classify(o.name(), i)))
            .collect();
        for need in [
            VoiceIn::Feats,
            VoiceIn::PLen,
            VoiceIn::Pitch,
            VoiceIn::PitchF,
            VoiceIn::Sid,
            VoiceIn::Rnd,
        ] {
            if !voice_map.iter().any(|(_, k)| *k == need) {
                return Err(VcError::VoiceSignature(format!(
                    "thiếu input {need:?}; model có: {:?} (cần bản export RVC có f0: feats,p_len,pitch,pitchf,sid,rnd)",
                    voice_map
                        .iter()
                        .map(|(n, _)| n.as_str())
                        .collect::<Vec<_>>()
                )));
            }
        }
        let sola = Sola::new(layout.block, layout.xfade, layout.search);
        let rng = Rng(0x9E37_79B9_7F4A_7C15);
        Ok(Self {
            _env: env,
            content,
            content_in,
            content_out,
            rmvpe,
            rmvpe_in,
            voice,
            voice_map,
            mel: MelFrontEnd::new(),
            layout,
            opts: opts.clone(),
            sola,
            window: vec![0.0; layout.window],
            semitones,
            rng,
            last: StageTimes::default(),
        })
    }

    pub fn block_len(&self) -> usize {
        self.layout.block
    }

    /// Nạp `block` mẫu mới (48 kHz), trả `block` mẫu giọng đã đổi (trễ `algorithmic_latency`).
    pub fn process_block(&mut self, block: &[f32]) -> Result<Vec<f32>, VcError> {
        assert_eq!(block.len(), self.layout.block);
        let t_all = stamp();
        let w = self.layout.window;
        self.window.copy_within(self.layout.block.., 0);
        self.window[w - self.layout.block..].copy_from_slice(block);

        // 1. 48k → 16k (+ đệm cho HuBERT)
        let t = stamp();
        let mut x16 = resample(&self.window, APP_SR, 16_000);
        x16.extend(std::iter::repeat_n(0.0, HUBERT_PAD16));
        let n16 = x16.len();
        let t_resample_in = us(t);

        // 2. ContentVec → [Th,768], nhân đôi lên 100 Hz
        let t = stamp();
        let frames = (w / STEP48) * 2 + 2; // = 2*Th
        let feats = {
            let input =
                Tensor::from_array((vec![1i64, n16 as i64], x16.clone())).map_err(ort_err)?;
            let outs = self
                .content
                .run(vec![(
                    Cow::Owned(self.content_in.clone()),
                    SessionInputValue::from(input),
                )])
                .map_err(ort_err)?;
            let (shape, data) = outs[self.content_out.as_str()]
                .try_extract_tensor::<f32>()
                .map_err(ort_err)?;
            let dims: Vec<i64> = shape.iter().copied().collect();
            let (th, ch) = (dims[dims.len() - 2] as usize, dims[dims.len() - 1] as usize);
            if ch != 768 {
                return Err(VcError::Config(format!(
                    "ContentVec ra {ch} chiều, cần 768 (RVC v2)"
                )));
            }
            let mut f = vec![0f32; frames * 768];
            for j in 0..frames {
                let src = (j / 2).min(th - 1);
                f[j * 768..(j + 1) * 768].copy_from_slice(&data[src * 768..(src + 1) * 768]);
            }
            f
        };
        let t_content = us(t);

        // 3. f0 → dịch bán cung → coarse
        let t = stamp();
        let mut f0 = match &mut self.rmvpe {
            Some(s) => {
                let (m, real, padded) = self.mel.log_mel(&x16);
                let input = Tensor::from_array((vec![1i64, mel::N_MELS as i64, padded as i64], m))
                    .map_err(ort_err)?;
                let outs = s
                    .run(vec![(
                        Cow::Owned(self.rmvpe_in.clone()),
                        SessionInputValue::from(input),
                    )])
                    .map_err(ort_err)?;
                let (shape, data) = outs[0].try_extract_tensor::<f32>().map_err(ort_err)?;
                let dims: Vec<i64> = shape.iter().copied().collect();
                let (a, b) = (dims[dims.len() - 2] as usize, dims[dims.len() - 1] as usize);
                // bố cục [T,360] hoặc [360,T]
                let sal: Vec<f32> = if b == 360 {
                    data[..real.min(a) * 360].to_vec()
                } else if a == 360 {
                    let mut v = vec![0f32; real.min(b) * 360];
                    for tt in 0..real.min(b) {
                        for k in 0..360 {
                            v[tt * 360 + k] = data[k * b + tt];
                        }
                    }
                    v
                } else {
                    return Err(VcError::Config(format!("RMVPE ra hình dạng lạ {dims:?}")));
                };
                mel::decode_salience(&sal, sal.len() / 360, 0.03)
            }
            None => pitch::yin(&x16, 16_000, mel::HOP),
        };
        f0.resize(frames, 0.0); // đệm 0 / cắt về đúng số khung
        pitch::shift_f0(
            &mut f0,
            f32::from_bits(self.semitones.load(Ordering::Relaxed)),
        );
        let coarse: Vec<i64> = f0.iter().map(|&v| pitch::f0_to_coarse(v)).collect();
        let t_f0 = us(t);

        // 4. generator
        let t = stamp();
        let audio_v = {
            let mut rnd = vec![0f32; 192 * frames];
            for v in rnd.iter_mut() {
                *v = self.rng.normal();
            }
            let mut inputs: Vec<(Cow<'static, str>, SessionInputValue<'static>)> =
                Vec::with_capacity(6);
            for (name, kind) in &self.voice_map {
                let v: SessionInputValue<'static> = match kind {
                    VoiceIn::Feats => {
                        Tensor::from_array((vec![1i64, frames as i64, 768], feats.clone()))
                            .map_err(ort_err)?
                            .into()
                    }
                    VoiceIn::PLen => Tensor::from_array((vec![1i64], vec![frames as i64]))
                        .map_err(ort_err)?
                        .into(),
                    VoiceIn::Pitch => {
                        Tensor::from_array((vec![1i64, frames as i64], coarse.clone()))
                            .map_err(ort_err)?
                            .into()
                    }
                    VoiceIn::PitchF => Tensor::from_array((vec![1i64, frames as i64], f0.clone()))
                        .map_err(ort_err)?
                        .into(),
                    VoiceIn::Sid => Tensor::from_array((vec![1i64], vec![self.opts.speaker_id]))
                        .map_err(ort_err)?
                        .into(),
                    VoiceIn::Rnd => Tensor::from_array((
                        vec![1i64, 192, frames as i64],
                        std::mem::take(&mut rnd),
                    ))
                    .map_err(ort_err)?
                    .into(),
                };
                inputs.push((Cow::Owned(name.clone()), v));
            }
            let outs = self.voice.run(inputs).map_err(ort_err)?;
            let (_, data) = outs[0].try_extract_tensor::<f32>().map_err(ort_err)?;
            data.to_vec()
        };
        let t_voice = us(t);

        // 5. về 48 kHz, cắt/đệm về đúng cửa sổ
        let t = stamp();
        let mut out48 = resample(&audio_v, self.opts.voice_sr, APP_SR);
        out48.resize(w, 0.0);
        let t_resample_out = us(t);

        // 6. SOLA: đoạn cần ghép nằm trước `right` mẫu cuối cửa sổ
        let t = stamp();
        let seg_len = self.sola.segment_len();
        let end = w - self.layout.right;
        let out = self.sola.process(&out48[end - seg_len..end]);
        let t_sola = us(t);

        let _ = FRAME_RATE; // 100 Hz cố định, ghi chú tại const
        self.last = StageTimes {
            resample_in: t_resample_in,
            content: t_content,
            f0: t_f0,
            voice: t_voice,
            resample_out: t_resample_out,
            sola: t_sola,
            total: us(t_all),
        };
        Ok(out)
    }
}

fn us(t: Stamp) -> f64 {
    stamp().0 - t.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_rounds_window_to_20ms() {
        let o = VcOptions {
            block_ms: 160,
            left_ctx_ms: 200,
            right_ctx_ms: 0,
            ..VcOptions::default()
        };
        let l = Layout::new(&o).unwrap();
        assert_eq!(l.window % 960, 0);
        assert!(l.window >= (200 + 160 + 20 + 10) * 48);
        assert_eq!(l.algorithmic_latency(), (160 + 20 + 10) * 48);
    }

    #[test]
    fn layout_rejects_odd_block() {
        let o = VcOptions {
            block_ms: 150,
            ..VcOptions::default()
        };
        assert!(Layout::new(&o).is_err());
    }

    #[test]
    fn classify_known_exports() {
        assert_eq!(classify("feats", 0), VoiceIn::Feats);
        assert_eq!(classify("phone", 0), VoiceIn::Feats);
        assert_eq!(classify("phone_lengths", 1), VoiceIn::PLen);
        assert_eq!(classify("p_len", 1), VoiceIn::PLen);
        assert_eq!(classify("pitch", 2), VoiceIn::Pitch);
        assert_eq!(classify("pitchf", 3), VoiceIn::PitchF);
        assert_eq!(classify("ds", 4), VoiceIn::Sid);
        assert_eq!(classify("sid", 4), VoiceIn::Sid);
        assert_eq!(classify("rnd", 5), VoiceIn::Rnd);
        assert_eq!(classify("zzz", 3), VoiceIn::PitchF);
    }

    #[test]
    fn rng_is_roughly_standard_normal() {
        let mut r = Rng(42);
        let v: Vec<f32> = (0..20_000).map(|_| r.normal()).collect();
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        let var = v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / v.len() as f32;
        assert!(
            mean.abs() < 0.05 && (var - 1.0).abs() < 0.08,
            "mean {mean} var {var}"
        );
    }
}
