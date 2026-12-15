//! Trộn clip soundboard vào đầu ra, SAU chuỗi xử lý (clip không bị đổi giọng).
//!
//! Chạy trên luồng audio nên không cấp phát, không khoá, và không bao giờ thả `Arc` ở đó: clip
//! kết thúc / bị dừng / bị đẩy ra đều đi về luồng UI qua ring ngược ([`Returned`]) để UI thả.
//! UI luôn giữ thêm một `Arc` của mỗi clip trong danh sách nên dù sao `drop` ở đây cũng chỉ trừ
//! số đếm, nhưng ta không dựa vào đó.

use std::sync::Arc;

use rtrb::{Consumer, Producer, PushError, RingBuffer};

/// Số clip phát cùng lúc.
pub const MAX_VOICES: usize = 4;
/// Ring ngược đủ lớn để không bao giờ đầy: hàng lệnh 256 + mọi giọng đang chạy, nhân đôi.
pub const RETURN_CAPACITY: usize = 1024;
/// Trần sau limiter mềm.
pub const CEILING: f32 = 0.99;
/// Dưới mức này limiter là đường thẳng (giọng không đổi khi soundboard im).
const KNEE: f32 = 0.8;

/// Một clip đã xong, trả về UI để thả.
pub struct Returned {
    pub id: u32,
    /// Chỉ để giữ `Arc` sống tới khi UI thả nó.
    #[expect(
        dead_code,
        reason = "held only to keep the Arc alive until the UI drops it"
    )]
    pub clip: Arc<[f32]>,
}

struct Voice {
    id: u32,
    clip: Arc<[f32]>,
    pos: usize,
    gain: f32,
    /// Thứ tự bắt đầu (nhỏ = cũ nhất, bị đẩy ra trước).
    age: u64,
}

pub struct Mixer {
    voices: [Option<Voice>; MAX_VOICES],
    back: Producer<Returned>,
    next_age: u64,
}

/// Limiter mềm: đường thẳng tới `KNEE`, trên đó cong dần tiệm cận `CEILING`.
pub fn soft_limit(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let a = x.abs();
    if a <= KNEE {
        return x;
    }
    let span = CEILING - KNEE;
    (KNEE + span * ((a - KNEE) / span).tanh()).copysign(x)
}

impl Mixer {
    /// Mixer cho luồng audio và đầu nhận ring ngược cho luồng UI.
    pub fn new() -> (Self, Consumer<Returned>) {
        let (back, rx) = RingBuffer::new(RETURN_CAPACITY);
        (
            Self {
                voices: [None, None, None, None],
                back,
                next_age: 0,
            },
            rx,
        )
    }

    pub fn active(&self) -> bool {
        self.voices.iter().any(Option::is_some)
    }

    #[cfg(test)]
    fn is_playing(&self, id: u32) -> bool {
        self.voices.iter().flatten().any(|v| v.id == id)
    }

    fn give_back(&mut self, id: u32, clip: Arc<[f32]>) {
        if let Err(PushError::Full(r)) = self.back.push(Returned { id, clip }) {
            // Không thể xảy ra (ring ≥ 4 × hàng lệnh); nhưng thà rò rỉ một Arc còn hơn giải phóng
            // bộ nhớ trên luồng audio.
            std::mem::forget(r);
        }
    }

    /// Bắt đầu phát. Cùng `id` đang phát thì phát lại từ đầu; hết chỗ thì đẩy clip cũ nhất ra.
    pub fn play(&mut self, id: u32, clip: Arc<[f32]>, gain: f32) {
        if clip.is_empty() {
            self.give_back(id, clip);
            return;
        }
        let slot = self
            .voices
            .iter()
            .position(|v| v.as_ref().is_some_and(|v| v.id == id))
            .or_else(|| self.voices.iter().position(Option::is_none))
            .or_else(|| {
                (0..MAX_VOICES).min_by_key(|&i| self.voices[i].as_ref().map_or(0, |v| v.age))
            })
            .unwrap_or(0);
        if let Some(old) = self.voices[slot].take() {
            self.give_back(old.id, old.clip);
        }
        self.next_age += 1;
        self.voices[slot] = Some(Voice {
            id,
            clip,
            pos: 0,
            gain: if gain.is_finite() { gain.max(0.0) } else { 0.0 },
            age: self.next_age,
        });
    }

    pub fn stop(&mut self, id: u32) {
        for i in 0..MAX_VOICES {
            if self.voices[i].as_ref().is_some_and(|v| v.id == id)
                && let Some(v) = self.voices[i].take()
            {
                self.give_back(v.id, v.clip);
            }
        }
    }

    pub fn stop_all(&mut self) {
        for i in 0..MAX_VOICES {
            if let Some(v) = self.voices[i].take() {
                self.give_back(v.id, v.clip);
            }
        }
    }

    /// Cộng mọi clip đang phát vào `buf`, rồi limiter nếu có clip. Im lặng → `buf` giữ nguyên.
    pub fn mix(&mut self, buf: &mut [f32]) {
        if !self.active() {
            return;
        }
        for i in 0..MAX_VOICES {
            let Some(v) = &mut self.voices[i] else {
                continue;
            };
            let n = buf.len().min(v.clip.len() - v.pos);
            for (o, s) in buf[..n].iter_mut().zip(&v.clip[v.pos..v.pos + n]) {
                *o += *s * v.gain;
            }
            v.pos += n;
            if v.pos >= v.clip.len()
                && let Some(done) = self.voices[i].take()
            {
                self.give_back(done.id, done.clip);
            }
        }
        for s in buf.iter_mut() {
            *s = soft_limit(*s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(v: f32, n: usize) -> Arc<[f32]> {
        vec![v; n].into()
    }

    fn drain(rx: &mut Consumer<Returned>) -> Vec<u32> {
        let mut ids = Vec::new();
        while let Ok(r) = rx.pop() {
            ids.push(r.id);
        }
        ids
    }

    #[test]
    fn silent_mixer_leaves_the_block_untouched() {
        let (mut m, _rx) = Mixer::new();
        let mut buf = [0.95f32, -0.9, 0.3];
        m.mix(&mut buf);
        assert_eq!(buf, [0.95, -0.9, 0.3]);
    }

    #[test]
    fn clip_is_added_with_gain_after_the_voice() {
        let (mut m, _rx) = Mixer::new();
        m.play(1, clip(0.2, 10), 0.5);
        let mut buf = [0.1f32; 4];
        m.mix(&mut buf);
        for s in buf {
            assert!((s - 0.2).abs() < 1e-6, "{s}");
        }
    }

    #[test]
    fn finished_clip_returns_its_arc_instead_of_dropping_it() {
        let (mut m, mut rx) = Mixer::new();
        let c = clip(0.1, 6);
        m.play(7, Arc::clone(&c), 1.0);
        let mut buf = [0.0f32; 4];
        m.mix(&mut buf);
        assert!(drain(&mut rx).is_empty());
        buf = [0.0; 4];
        m.mix(&mut buf);
        assert!(!m.active());
        // Mixer đã buông, nhưng Arc còn nằm trong ring (chưa bị thả ở "luồng audio").
        assert_eq!(Arc::strong_count(&c), 2);
        let r = rx.pop().unwrap();
        assert_eq!(r.id, 7);
        drop(r);
        assert_eq!(Arc::strong_count(&c), 1);
        // 2 mẫu cuối của clip, phần còn lại im.
        assert_eq!(buf, [0.1, 0.1, 0.0, 0.0]);
    }

    #[test]
    fn fifth_clip_evicts_the_oldest_and_returns_it() {
        let (mut m, mut rx) = Mixer::new();
        for id in 1..=4 {
            m.play(id, clip(0.05, 1000), 1.0);
        }
        m.play(5, clip(0.05, 1000), 1.0);
        assert_eq!(drain(&mut rx), vec![1]);
        assert!(!m.is_playing(1));
        assert!((2..=5).all(|id| m.is_playing(id)));
        // Chỉ 4 clip cộng vào: 4 × 0.05.
        let mut buf = [0.0f32; 2];
        m.mix(&mut buf);
        assert!((buf[0] - 0.2).abs() < 1e-6);
    }

    #[test]
    fn replaying_the_same_id_restarts_it() {
        let (mut m, mut rx) = Mixer::new();
        m.play(1, clip(0.1, 100), 1.0);
        let mut buf = [0.0f32; 50];
        m.mix(&mut buf);
        m.play(1, clip(0.1, 100), 1.0);
        assert_eq!(drain(&mut rx), vec![1]);
        m.mix(&mut buf);
        m.mix(&mut buf);
        assert!(!m.active());
    }

    #[test]
    fn stop_and_stop_all_return_everything() {
        let (mut m, mut rx) = Mixer::new();
        m.play(1, clip(0.1, 100), 1.0);
        m.play(2, clip(0.1, 100), 1.0);
        m.play(3, clip(0.1, 100), 1.0);
        m.stop(2);
        assert_eq!(drain(&mut rx), vec![2]);
        m.stop(99);
        assert!(drain(&mut rx).is_empty());
        m.stop_all();
        let mut ids = drain(&mut rx);
        ids.sort();
        assert_eq!(ids, vec![1, 3]);
        assert!(!m.active());
    }

    #[test]
    fn empty_clip_is_returned_immediately() {
        let (mut m, mut rx) = Mixer::new();
        m.play(1, Vec::new().into(), 1.0);
        assert!(!m.active());
        assert_eq!(drain(&mut rx), vec![1]);
    }

    #[test]
    fn limiter_is_transparent_below_the_knee_and_never_exceeds_the_ceiling() {
        assert_eq!(soft_limit(0.5), 0.5);
        assert_eq!(soft_limit(-0.8), -0.8);
        for x in [0.81f32, 1.0, 1.5, 3.0, 100.0] {
            let y = soft_limit(x);
            assert!(y > 0.8 && y <= CEILING, "{x} -> {y}");
            assert_eq!(soft_limit(-x), -y);
        }
        // Đơn điệu, không đảo chiều ở đầu gối.
        assert!(soft_limit(0.9) < soft_limit(1.2));
        assert_eq!(soft_limit(f32::NAN), 0.0);
        let (mut m, _rx) = Mixer::new();
        for id in 1..=4 {
            m.play(id, clip(0.9, 8), 1.0);
        }
        let mut buf = [0.7f32; 8];
        m.mix(&mut buf);
        assert!(buf.iter().all(|s| *s <= CEILING));
    }

    #[test]
    fn full_return_ring_never_drops_on_the_audio_side() {
        let (mut m, mut rx) = Mixer::new();
        let c = clip(0.1, 4);
        // Đẩy ring ngược tới đầy bằng clip rỗng: mỗi lần play trả ngay một Arc.
        for _ in 0..RETURN_CAPACITY + 5 {
            m.play(1, Vec::new().into(), 1.0);
        }
        m.play(2, Arc::clone(&c), 1.0);
        m.stop(2);
        // Lần trả này gặp ring đầy: Arc bị rò (forget) chứ không bị thả ở mixer.
        assert_eq!(Arc::strong_count(&c), 2);
        let mut n = 0;
        while rx.pop().is_ok() {
            n += 1;
        }
        assert_eq!(n, RETURN_CAPACITY);
    }
}
