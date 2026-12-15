//! Lọc ồn "Tốt": DeepFilterNet 3 (tract). Model nhúng sẵn trong crate `deep_filter`.
//!
//! tract cấp phát ở mỗi khung (clone phổ, tensor đầu ra) nên KHÔNG chạy được trên luồng
//! audio. Luồng audio chỉ gom khung 480 mẫu rồi đẩy vào ring buffer; một luồng nền chạy
//! model và trả khung đã lọc qua ring buffer thứ hai. Hàng đợi ra được nạp sẵn `PRIME`
//! mẫu 0 nên luồng nền có `PRIME - HOP` mẫu (5 ms) để kịp; trễ quá thì mẫu đó lấy từ
//! bản gốc đã trễ (không im lặng) và số mẫu "nợ" được bỏ đi khi dữ liệu về muộn để độ
//! trễ luôn cố định.
//!
//! `offline = true`: vẫn chạy model trên luồng nền (nên chain luôn `Send`) nhưng luồng gọi
//! chờ kết quả của từng khung (chặn, KHÔNG dùng cho audio thật): tất định, không underrun,
//! nhanh hơn thời gian thực; cho render/test. Cùng độ trễ, cùng số mẫu ra.

use crate::util::Delay;
use df::tract::{DfParams, DfTract, RuntimeParams};
use ndarray::{ArrayView2, ArrayViewMut2};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Kích thước khung của DFN3 (hop 10 ms ở 48 kHz).
pub const HOP: usize = 480;
/// Mẫu 0 nạp sẵn vào hàng đợi ra: một khung gom + 5 ms dư cho luồng nền.
const PRIME: usize = HOP + 240;
/// Đưa tín hiệu vào model nhỏ đi 4 lần để chừa headroom (input_gain tới +24 dB).
const IN_SCALE: f32 = 0.25;
/// Khung ngập quá số này (khung chưa xử lý) thì coi như luồng nền kẹt.
const IN_FRAMES: usize = 64;

/// Khung thêm vào model sau khi bật để trạng thái ổn định trước khi trộn lên.
pub const WARM_SAMPLES: usize = 3 * HOP;

#[expect(
    clippy::expect_used,
    reason = "model DFN3 nhúng sẵn trong binary; dựng lỗi nghĩa là build hỏng, không phục hồi được lúc chạy"
)]
fn new_df() -> DfTract {
    // atten_lim 100 dB = không giới hạn; mức lọc do chain trộn dry/wet ở ngoài, vì
    // `set_atten_lim(<0.01)` làm model trả thẳng đầu vào (không trễ), phá căn thời gian.
    let rp = RuntimeParams::default_with_ch(1);
    DfTract::new(DfParams::default(), &rp).expect("không dựng được DeepFilterNet")
}

/// Model + bản gốc sạch để reset khi bật lại (trạng thái cũ thuộc về âm thanh trước đó).
struct Runner {
    df: DfTract,
    fresh: DfTract,
    was_active: bool,
}

impl Runner {
    fn new(df: DfTract) -> Self {
        Self {
            fresh: df.clone(),
            df,
            was_active: false,
        }
    }

    /// `frame[0]` là cờ bật; `frame[1..]` là HOP mẫu. Ghi HOP mẫu ra `out`.
    #[expect(
        clippy::expect_used,
        reason = "hình dạng (1, HOP) khớp độ dài slice nhờ kiểu mảng cố định"
    )]
    fn run(&mut self, frame: &[f32; HOP + 1], out: &mut [f32; HOP]) {
        let active = frame[0] > 0.5;
        if !active {
            self.was_active = false;
            out.fill(0.0);
            return;
        }
        if !self.was_active {
            self.df = self.fresh.clone();
            self.was_active = true;
        }
        let noisy = ArrayView2::from_shape((1, HOP), &frame[1..]).expect("shape");
        let enh = ArrayViewMut2::from_shape((1, HOP), &mut out[..]).expect("shape");
        if self.df.process(noisy, enh).is_err() {
            out.fill(0.0);
        }
        for v in out.iter_mut() {
            *v = if v.is_finite() { *v / IN_SCALE } else { 0.0 };
        }
    }
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    /// Model đã dựng xong (độ trễ thuật toán đã ghi vào `algo`).
    built: AtomicBool,
    algo: AtomicU32,
    /// Model đã làm nóng xong, sẵn sàng nhận khung.
    ready: AtomicBool,
    underruns: AtomicU32,
}

struct Backend {
    tx: Producer<f32>,
    rx: Consumer<f32>,
    thread: Option<JoinHandle<()>>,
    /// Chờ kết quả từng khung (offline).
    blocking: bool,
}

pub struct StrongDenoiser {
    backend: Backend,
    shared: Arc<Shared>,
    inbuf: Box<[f32; HOP + 1]>,
    pos: usize,
    active: bool,
    dry: Delay,
    latency: usize,
    /// Mẫu ra đang nợ (underrun) cần bỏ khi dữ liệu về muộn.
    owed: usize,
    /// Số lần đọc kế tiếp không lấy từ hàng đợi (bù khung vào bị rớt).
    hold: usize,
}

/// Độ trễ STFT (fft - hop) + lookahead của model, như bin enhance_wav của DeepFilterNet.
fn algo_latency(df: &DfTract) -> usize {
    assert_eq!(df.sr, 48_000, "DeepFilterNet cần 48 kHz");
    assert_eq!(df.hop_size, HOP, "hop DeepFilterNet khác dự kiến");
    df.fft_size - df.hop_size + df.lookahead * df.hop_size
}

// DfTract không `Send` (Rc trong tract) nên model được dựng ngay trên luồng nền.
fn worker_main(mut rx_in: Consumer<f32>, mut tx_out: Producer<f32>, shared: Arc<Shared>) {
    let df = new_df();
    shared.algo.store(algo_latency(&df) as u32, Relaxed);
    shared.built.store(true, Relaxed);
    let mut runner = Runner::new(df);
    // Làm nóng tract (khởi tạo lười, cache) trên bản sao rồi bỏ đi.
    {
        let mut warm = Runner::new(runner.fresh.clone());
        let mut frame = [0.0f32; HOP + 1];
        let mut out = [0.0f32; HOP];
        frame[0] = 1.0;
        let mut seed = 0x9E37_79B9u32;
        for _ in 0..6 {
            for v in &mut frame[1..] {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *v = ((seed >> 8) as f32 / (1 << 24) as f32 - 0.5) * 2e-3;
            }
            warm.run(&frame, &mut out);
        }
    }
    shared.ready.store(true, Relaxed);
    let mut frame = [0.0f32; HOP + 1];
    let mut out = [0.0f32; HOP];
    let mut idle = 0u32;
    while !shared.stop.load(Relaxed) {
        if rx_in.pop_entire_slice(&mut frame).is_err() {
            idle += 1;
            if idle < 40 {
                std::thread::yield_now();
            } else {
                std::thread::sleep(Duration::from_micros(250));
            }
            continue;
        }
        idle = 0;
        runner.run(&frame, &mut out);
        // Hàng đợi ra đủ lớn; nếu đầy (luồng audio chết) thì bỏ khung.
        let _ = tx_out.push_entire_slice(&out);
    }
}

impl StrongDenoiser {
    #[expect(
        clippy::expect_used,
        reason = "tạo luồng nền chỉ lỗi khi hệ điều hành hết tài nguyên; constructor không trả Result"
    )]
    pub fn new(offline: bool) -> Self {
        let shared = Arc::new(Shared::default());
        let (tx_in, rx_in) = RingBuffer::<f32>::new((HOP + 1) * IN_FRAMES);
        let (mut tx_out, rx_out) = RingBuffer::<f32>::new(PRIME + HOP * 16);
        for _ in 0..PRIME {
            let _ = tx_out.push(0.0);
        }
        let sh = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("timbre-deepfilter".into())
            .spawn(move || worker_main(rx_in, tx_out, sh))
            .expect("không tạo được luồng DeepFilterNet");
        let t = Instant::now();
        while !shared.built.load(Relaxed) && t.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(2));
        }
        let backend = Backend {
            tx: tx_in,
            rx: rx_out,
            thread: Some(thread),
            blocking: offline,
        };
        let algo = shared.algo.load(Relaxed) as usize;
        let latency = algo + PRIME;
        Self {
            backend,
            shared,
            inbuf: Box::new([0.0; HOP + 1]),
            pos: 0,
            active: false,
            dry: Delay::new(latency),
            latency,
            owed: 0,
            hold: 0,
        }
    }

    /// Độ trễ mẫu (wet và dry cùng độ trễ này).
    pub fn latency(&self) -> usize {
        self.latency
    }

    /// Chờ luồng nền dựng + làm nóng xong (chỉ gọi lúc khởi tạo, không ở luồng audio).
    pub fn wait_ready(&self) {
        let t = Instant::now();
        while !self.shared.ready.load(Relaxed) && t.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Số lần luồng nền trả trễ so với hạn (tích luỹ).
    pub fn underruns(&self) -> u32 {
        self.shared.underruns.load(Relaxed)
    }

    /// Bật/tắt chạy model (có hiệu lực từ khung kế tiếp). Tắt thì không tốn CPU.
    pub fn set_active(&mut self, on: bool) {
        self.active = on;
    }

    fn submit(&mut self) {
        self.inbuf[0] = if self.active { 1.0 } else { 0.0 };
        let be = &mut self.backend;
        let before = be.rx.slots();
        if be.tx.push_entire_slice(&self.inbuf[..]).is_err() {
            // Luồng nền kẹt: bỏ khung, bù bằng HOP lần đọc không lấy từ hàng đợi.
            self.hold += HOP;
        } else if be.blocking {
            let t = Instant::now();
            while be.rx.slots() < before + HOP && t.elapsed() < Duration::from_secs(10) {
                std::thread::yield_now();
            }
        }
    }

    fn pop(&mut self) -> Option<f32> {
        self.backend.rx.pop().ok()
    }

    /// Một mẫu vào; trả (mẫu đã lọc, mẫu gốc đã trễ cùng độ trễ).
    #[inline]
    pub fn process(&mut self, x: f32) -> (f32, f32) {
        let dry = self.dry.process(x);
        let wet = if self.hold > 0 {
            self.hold -= 1;
            dry
        } else {
            while self.owed > 0 {
                if self.pop().is_none() {
                    break;
                }
                self.owed -= 1;
            }
            match self.pop() {
                Some(v) => v,
                None => {
                    self.owed += 1;
                    self.shared.underruns.fetch_add(1, Relaxed);
                    dry
                }
            }
        };
        self.inbuf[1 + self.pos] = (x * IN_SCALE).clamp(-1.0, 1.0);
        self.pos += 1;
        if self.pos == HOP {
            self.pos = 0;
            self.submit();
        }
        (wet, dry)
    }
}

impl Drop for StrongDenoiser {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        if let Some(t) = self.backend.thread.take() {
            let _ = t.join();
        }
    }
}
