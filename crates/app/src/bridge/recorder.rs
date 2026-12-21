//! Thu thử 5 giây: chỉ ghi bản GỐC (mic, trước chuỗi). Bản "đã đổi" được dựng lúc nghe bằng preset đang
//! chọn (xem `audition`), nên không cần ghi bản sau chuỗi.
//!
//! Bộ đệm cấp phát sẵn lúc dựng session, luồng audio chỉ ghi vào bằng store atomic (không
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
    orig_n: AtomicUsize,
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
}

pub fn recorder() -> (Recorder, RecWriter) {
    let shared = Arc::new(Shared {
        orig: buffer(),
        orig_n: AtomicUsize::new(0),
        state: AtomicU8::new(IDLE),
    });
    (
        Recorder {
            shared: Arc::clone(&shared),
        },
        RecWriter {
            shared,
            active: false,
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

    /// Lấy bản gốc (48 kHz mono) khi đã xong; sau đó về rảnh. Chỉ UI gọi.
    pub fn take(&self) -> Option<Arc<[f32]>> {
        if self.shared.state.load(Acquire) != DONE {
            return None;
        }
        let out = load(&self.shared.orig);
        self.shared.state.store(IDLE, Release);
        Some(out)
    }
}

impl RecWriter {
    /// Trước chuỗi: ghi bản gốc.
    pub fn record(&mut self, input: &[f32]) {
        match self.shared.state.load(Acquire) {
            ARMED => {
                self.shared.orig_n.store(0, Relaxed);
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

    fn run(w: &mut RecWriter, start: usize, blocks: usize, block: usize) -> usize {
        let mut t = start;
        for _ in 0..blocks {
            let input: Vec<f32> = (t..t + block).map(|i| i as f32).collect();
            w.record(&input);
            t += block;
        }
        t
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
    fn records_the_original_for_5_seconds() {
        let (r, mut w) = recorder();
        assert!(r.arm());
        assert!(!r.arm(), "đang thu thì không arm lại");
        assert!(r.busy());
        // Chưa đủ 5 s: chưa xong, tiến độ tăng.
        let mut t = run(&mut w, 0, 250, 480);
        assert!(r.busy());
        let p = r.progress();
        assert!((0.4..0.6).contains(&p), "{p}");
        assert!(r.take().is_none());
        while r.busy() {
            t = run(&mut w, t, 1, 480);
        }
        let orig = r.take().unwrap();
        assert_eq!(orig.len(), REC_FRAMES);
        assert_eq!(orig[0], 0.0);
        assert_eq!(orig[REC_FRAMES - 1], (REC_FRAMES - 1) as f32);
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
