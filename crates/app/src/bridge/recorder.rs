//! Thu thử 5 giây: ghi đồng thời bản GỐC (trước chuỗi) và bản ĐÃ ĐỔI (sau chuỗi, trước soundboard).
//!
//! Hai bộ đệm cấp phát sẵn lúc dựng session, luồng audio chỉ ghi vào bằng store atomic (không
//! cấp phát, không khoá). Quy trình trạng thái: `Idle → Armed (UI) → Recording (audio) → Done (audio)
//! → Idle (UI lấy dữ liệu)`. Số đếm do luồng audio đặt lại khi nhận `Armed` nên UI không bao giờ
//! tranh ghi với nó.

use std::sync::Arc;
use std::sync::atomic::{
    AtomicU8, AtomicU32, AtomicUsize,
    Ordering::{Acquire, Relaxed, Release},
};

use timbre_dsp::SAMPLE_RATE;

/// Độ dài một lần thu.
pub const REC_SECONDS: usize = 5;
pub const REC_FRAMES: usize = REC_SECONDS * SAMPLE_RATE as usize;

const IDLE: u8 = 0;
const ARMED: u8 = 1;
const RECORDING: u8 = 2;
const DONE: u8 = 3;

struct Shared {
    orig: Box<[AtomicU32]>,
    proc: Box<[AtomicU32]>,
    orig_n: AtomicUsize,
    proc_n: AtomicUsize,
    state: AtomicU8,
}

fn buffer() -> Box<[AtomicU32]> {
    (0..REC_FRAMES).map(|_| AtomicU32::new(0)).collect()
}

fn store(dst: &[AtomicU32], at: usize, src: &[f32]) -> usize {
    let n = src.len().min(dst.len().saturating_sub(at));
    for (d, s) in dst[at..at + n].iter().zip(src) {
        d.store(s.to_bits(), Relaxed);
    }
    n
}

fn load(src: &[AtomicU32]) -> Arc<[f32]> {
    src.iter()
        .map(|a| f32::from_bits(a.load(Relaxed)))
        .collect()
}

/// Kết quả một lần thu: (gốc, đã đổi), 48 kHz mono.
pub type Take = (Arc<[f32]>, Arc<[f32]>);

/// Đầu UI: bật thu, xem tiến độ, lấy kết quả.
#[derive(Clone)]
pub struct Recorder {
    shared: Arc<Shared>,
}

/// Đầu luồng audio.
pub struct RecWriter {
    shared: Arc<Shared>,
    /// Đã nhận `Armed` và đang ghi lần này.
    active: bool,
    /// Số mẫu đầu của bản đã đổi còn phải bỏ (độ trễ chuỗi) để hai bản cùng nội dung.
    skip_left: usize,
}

pub fn recorder() -> (Recorder, RecWriter) {
    let shared = Arc::new(Shared {
        orig: buffer(),
        proc: buffer(),
        orig_n: AtomicUsize::new(0),
        proc_n: AtomicUsize::new(0),
        state: AtomicU8::new(IDLE),
    });
    (
        Recorder {
            shared: Arc::clone(&shared),
        },
        RecWriter {
            shared,
            active: false,
            skip_left: 0,
        },
    )
}

impl Recorder {
    /// Bắt đầu một lần thu mới. `false` nếu đang thu dở.
    pub fn arm(&self) -> bool {
        let s = &self.shared.state;
        s.compare_exchange(IDLE, ARMED, Release, Relaxed).is_ok()
            || s.compare_exchange(DONE, ARMED, Release, Relaxed).is_ok()
    }

    /// Đang chờ hoặc đang ghi.
    pub fn busy(&self) -> bool {
        matches!(self.shared.state.load(Acquire), ARMED | RECORDING)
    }

    /// 0..1 theo số mẫu bản gốc đã ghi.
    pub fn progress(&self) -> f32 {
        match self.shared.state.load(Acquire) {
            RECORDING => self.shared.orig_n.load(Acquire) as f32 / REC_FRAMES as f32,
            DONE => 1.0,
            _ => 0.0,
        }
    }

    /// Huỷ lần thu đang chạy (hoặc bỏ kết quả chưa lấy).
    pub fn cancel(&self) {
        self.shared.state.store(IDLE, Release);
    }

    /// Lấy (gốc, đã đổi) khi đã xong; sau đó về rảnh. Chỉ UI gọi.
    pub fn take(&self) -> Option<Take> {
        if self.shared.state.load(Acquire) != DONE {
            return None;
        }
        let out = (load(&self.shared.orig), load(&self.shared.proc));
        self.shared.state.store(IDLE, Release);
        Some(out)
    }
}

impl RecWriter {
    /// Trước chuỗi: ghi bản gốc. `latency`: độ trễ chuỗi (mẫu).
    pub fn begin(&mut self, input: &[f32], latency: usize) {
        match self.shared.state.load(Acquire) {
            ARMED => {
                self.shared.orig_n.store(0, Relaxed);
                self.shared.proc_n.store(0, Relaxed);
                self.skip_left = latency;
                self.active = true;
                self.shared.state.store(RECORDING, Release);
            }
            RECORDING if self.active => {}
            _ => {
                self.active = false;
                return;
            }
        }
        let at = self.shared.orig_n.load(Relaxed);
        let n = store(&self.shared.orig, at, input);
        self.shared.orig_n.store(at + n, Release);
    }

    /// Sau chuỗi (trước soundboard): ghi bản đã đổi, bỏ phần trễ đầu.
    pub fn end(&mut self, output: &[f32]) {
        if !self.active {
            return;
        }
        let skip = self.skip_left.min(output.len());
        self.skip_left -= skip;
        let at = self.shared.proc_n.load(Relaxed);
        let n = store(&self.shared.proc, at, &output[skip..]);
        self.shared.proc_n.store(at + n, Release);
        if at + n >= REC_FRAMES {
            // Bị huỷ giữa chừng (state = Idle) thì không bật lại thành Done.
            let _ = self
                .shared
                .state
                .compare_exchange(RECORDING, DONE, Release, Relaxed);
            self.active = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(w: &mut RecWriter, latency: usize, blocks: usize, block: usize) {
        let mut t = 0usize;
        for _ in 0..blocks {
            let input: Vec<f32> = (t..t + block).map(|i| i as f32).collect();
            w.begin(&input, latency);
            // "Chuỗi" giả: trễ đúng `latency` mẫu (mẫu i ra ở thời điểm i + latency).
            let out: Vec<f32> = (t..t + block)
                .map(|i| {
                    if i >= latency {
                        (i - latency) as f32
                    } else {
                        -1.0
                    }
                })
                .collect();
            w.end(&out);
            t += block;
        }
    }

    #[test]
    fn idle_writer_writes_nothing_and_progress_is_zero() {
        let (r, mut w) = recorder();
        run(&mut w, 0, 10, 480);
        assert!(!r.busy());
        assert_eq!(r.progress(), 0.0);
        assert!(r.take().is_none());
    }

    #[test]
    fn records_both_streams_aligned_for_5_seconds() {
        let (r, mut w) = recorder();
        assert!(r.arm());
        assert!(!r.arm(), "đang thu thì không arm lại");
        assert!(r.busy());
        let latency = 2880;
        // Chưa đủ 5 s: chưa xong, tiến độ tăng.
        run(&mut w, latency, 250, 480);
        assert!(r.busy());
        let p = r.progress();
        assert!((0.4..0.6).contains(&p), "{p}");
        assert!(r.take().is_none());
        // Phần còn lại (cộng đuôi trễ) → Done.
        let mut w2 = w;
        let mut t = 250 * 480usize;
        while r.busy() {
            let input: Vec<f32> = (t..t + 480).map(|i| i as f32).collect();
            w2.begin(&input, latency);
            let out: Vec<f32> = (t..t + 480).map(|i| (i - latency) as f32).collect();
            w2.end(&out);
            t += 480;
        }
        let (orig, proc) = r.take().unwrap();
        assert_eq!((orig.len(), proc.len()), (REC_FRAMES, REC_FRAMES));
        // Cùng nội dung: mẫu k của hai bản tương ứng nhau.
        assert_eq!(orig[0], 0.0);
        assert_eq!(proc[0], 0.0);
        assert_eq!(orig[REC_FRAMES - 1], (REC_FRAMES - 1) as f32);
        assert_eq!(proc[REC_FRAMES - 1], (REC_FRAMES - 1) as f32);
        assert_eq!(r.progress(), 0.0);
        // Lấy xong thì rảnh, thu lại được.
        assert!(r.arm());
    }

    #[test]
    fn cancel_stops_writing_and_discards() {
        let (r, mut w) = recorder();
        r.arm();
        run(&mut w, 0, 100, 480);
        r.cancel();
        run(&mut w, 0, 400, 480);
        assert!(!r.busy());
        assert!(r.take().is_none());
        // Thu lại từ đầu, không dính số đếm cũ.
        assert!(r.arm());
        run(&mut w, 0, 10, 480);
        assert!(r.progress() < 0.2);
    }
}
