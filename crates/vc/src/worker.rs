//! Luồng worker + hai ring buffer SPSC: callback audio chỉ `push`/`pull` (không khoá, không cấp phát),
//! mọi tính toán nặng (ONNX) chạy trên luồng riêng.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rtrb::{Consumer, Producer, RingBuffer};

/// Bộ xử lý theo khối chạy trên worker.
pub trait BlockProcessor: Send + 'static {
    /// Số mẫu đầu vào mỗi lần gọi (cũng là số mẫu đầu ra).
    fn block_len(&self) -> usize;
    /// `input.len() == block_len()`; ghi đúng `block_len()` mẫu vào `out` (đã clear).
    fn process(&mut self, input: &[f32], out: &mut Vec<f32>);
}

/// Bộ đếm dùng chung, đọc được từ mọi luồng.
#[derive(Default)]
pub struct Counters {
    pub blocks: AtomicU64,
    /// Mẫu đầu vào bị bỏ vì ring đầy (worker chạy không kịp).
    pub dropped_in: AtomicU64,
    /// Mẫu `pull` đòi mà chưa có (sau khi đã có đầu ra đầu tiên).
    pub underrun: AtomicU64,
    pub last_block_us: AtomicU64,
    pub max_block_us: AtomicU64,
}

pub struct Worker {
    tx: Producer<f32>,
    rx: Consumer<f32>,
    stop: Arc<AtomicBool>,
    pub counters: Arc<Counters>,
    started: bool,
    join: Option<JoinHandle<()>>,
}

impl Worker {
    /// `ring_samples`: dung lượng mỗi ring (vd 4 s · 48 kHz).
    #[expect(
        clippy::expect_used,
        reason = "tạo luồng chỉ lỗi khi hệ điều hành hết tài nguyên; spawn không trả Result"
    )]
    pub fn spawn<P: BlockProcessor>(mut proc: P, ring_samples: usize) -> Self {
        let (in_tx, mut in_rx) = RingBuffer::<f32>::new(ring_samples);
        let (mut out_tx, out_rx) = RingBuffer::<f32>::new(ring_samples);
        let stop = Arc::new(AtomicBool::new(false));
        let counters = Arc::new(Counters::default());
        let (stop2, c2) = (Arc::clone(&stop), Arc::clone(&counters));
        let join = thread::Builder::new()
            .name("timbre-vc".into())
            .spawn(move || {
                let n = proc.block_len();
                let mut buf = vec![0f32; n];
                let mut out = Vec::with_capacity(n);
                while !stop2.load(Ordering::Acquire) {
                    if in_rx.slots() < n {
                        thread::sleep(Duration::from_millis(1));
                        continue;
                    }
                    for v in buf.iter_mut() {
                        *v = in_rx.pop().unwrap_or(0.0);
                    }
                    let t = std::time::Instant::now();
                    out.clear();
                    proc.process(&buf, &mut out);
                    let us = t.elapsed().as_micros() as u64;
                    c2.last_block_us.store(us, Ordering::Relaxed);
                    c2.max_block_us.fetch_max(us, Ordering::Relaxed);
                    for &v in &out {
                        // ring đầu ra đầy (người dùng không pull) → bỏ mẫu mới nhất.
                        let _ = out_tx.push(v);
                    }
                    c2.blocks.fetch_add(1, Ordering::Relaxed);
                }
            })
            .expect("spawn timbre-vc worker");
        Self {
            tx: in_tx,
            rx: out_rx,
            stop,
            counters,
            started: false,
            join: Some(join),
        }
    }

    /// Đẩy mẫu vào; trả số mẫu nhận được (phần dư bị bỏ và tính vào `dropped_in`).
    pub fn push(&mut self, samples: &[f32]) -> usize {
        let room = self.tx.slots().min(samples.len());
        for &v in &samples[..room] {
            let _ = self.tx.push(v);
        }
        if room < samples.len() {
            self.counters
                .dropped_in
                .fetch_add((samples.len() - room) as u64, Ordering::Relaxed);
        }
        room
    }

    /// Lấy tối đa `out.len()` mẫu; trả số mẫu thực có (người gọi tự điền 0 phần còn lại).
    pub fn pull(&mut self, out: &mut [f32]) -> usize {
        let n = self.rx.slots().min(out.len());
        for slot in out[..n].iter_mut() {
            *slot = self.rx.pop().unwrap_or(0.0);
        }
        if n > 0 {
            self.started = true;
        }
        if self.started && n < out.len() {
            self.counters
                .underrun
                .fetch_add((out.len() - n) as u64, Ordering::Relaxed);
        }
        n
    }

    /// Số mẫu đầu ra đang chờ.
    pub fn available(&self) -> usize {
        self.rx.slots()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Gain(f32, usize);
    impl BlockProcessor for Gain {
        fn block_len(&self) -> usize {
            self.1
        }
        fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
            out.extend(input.iter().map(|v| v * self.0));
        }
    }

    fn drain(w: &mut Worker, want: usize) -> Vec<f32> {
        let mut got = Vec::new();
        let mut tmp = [0f32; 100];
        for _ in 0..2000 {
            let n = w.pull(&mut tmp);
            got.extend_from_slice(&tmp[..n]);
            if got.len() >= want {
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }
        got
    }

    #[test]
    fn passes_blocks_in_order_across_odd_push_sizes() {
        let mut w = Worker::spawn(Gain(2.0, 256), 8192);
        let input: Vec<f32> = (0..2560).map(|i| i as f32).collect();
        for chunk in input.chunks(97) {
            assert_eq!(w.push(chunk), chunk.len());
        }
        let got = drain(&mut w, 2560);
        assert_eq!(got.len(), 2560);
        assert!(got.iter().enumerate().all(|(i, v)| *v == 2.0 * i as f32));
        assert_eq!(w.counters.blocks.load(Ordering::Relaxed), 10);
        assert_eq!(w.counters.dropped_in.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn partial_block_waits() {
        let mut w = Worker::spawn(Gain(1.0, 256), 4096);
        w.push(&[1.0; 255]);
        thread::sleep(Duration::from_millis(30));
        assert_eq!(w.available(), 0);
        w.push(&[1.0; 1]);
        assert_eq!(drain(&mut w, 256).len(), 256);
    }

    #[test]
    fn overflow_is_counted_not_blocking() {
        let mut w = Worker::spawn(Gain(1.0, 1 << 20), 1024); // block lớn hơn ring → worker không bao giờ chạy
        assert_eq!(w.push(&vec![0.0; 3000]), 1024);
        assert_eq!(w.counters.dropped_in.load(Ordering::Relaxed), 3000 - 1024);
    }

    #[test]
    fn drop_stops_thread() {
        let w = Worker::spawn(Gain(1.0, 64), 1024);
        drop(w); // không treo = đạt
    }
}
