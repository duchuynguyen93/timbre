//! Trạng thái chia sẻ giữa luồng audio và UI: chỉ atomic.

use std::sync::atomic::{
    AtomicU32,
    Ordering::Relaxed,
    Ordering::{Acquire, Release},
};

#[derive(Debug, Default)]
pub struct AtomicF32(AtomicU32);

impl AtomicF32 {
    pub fn new(v: f32) -> Self {
        Self(AtomicU32::new(v.to_bits()))
    }
    #[inline]
    pub fn load(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
    #[inline]
    pub fn store(&self, v: f32) {
        self.0.store(v.to_bits(), Relaxed);
    }
}

/// Số đo liên tục của chuỗi xử lý.
#[derive(Debug, Default)]
pub struct ChainStatus {
    /// Tần số cắt dò được từ phổ dài hạn (0 = chưa đủ dữ liệu).
    pub detected_cutoff_hz: AtomicF32,
    /// Tần số cắt Clear Mic đang dùng (0 = không bandwidth extension).
    pub effective_cutoff_hz: AtomicF32,
    /// Xác suất có tiếng nói 0..1 (từ bộ lọc ồn).
    pub voice_activity: AtomicF32,
    /// Số mẫu lọc ồn Strong đến muộn (tích luỹ, 0 = luồng nền theo kịp).
    pub denoise_underruns: AtomicU32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalibrationState {
    Idle,
    Running,
    Done,
    /// Không đủ tiếng nói trong thời gian đo.
    Failed,
}

/// Kết quả hiệu chỉnh mic. Ghi bởi luồng audio, đọc bởi UI.
#[derive(Debug, Default)]
pub struct CalibrationShared {
    state: AtomicU32,
    progress: AtomicF32,
    gains: [AtomicF32; 7],
}

impl CalibrationShared {
    pub fn state(&self) -> CalibrationState {
        match self.state.load(Acquire) {
            1 => CalibrationState::Running,
            2 => CalibrationState::Done,
            3 => CalibrationState::Failed,
            _ => CalibrationState::Idle,
        }
    }

    /// 0..1.
    pub fn progress(&self) -> f32 {
        self.progress.load()
    }

    /// 7 gain (dB) cho các băng 125,250,500,1k,2k,4k,8k; hợp lệ khi state = Done.
    pub fn gains_db(&self) -> [f32; 7] {
        std::array::from_fn(|i| self.gains[i].load())
    }

    pub(crate) fn set_state(&self, s: CalibrationState) {
        let v = match s {
            CalibrationState::Idle => 0,
            CalibrationState::Running => 1,
            CalibrationState::Done => 2,
            CalibrationState::Failed => 3,
        };
        self.state.store(v, Release);
    }

    pub(crate) fn set_progress(&self, p: f32) {
        self.progress.store(p);
    }

    pub(crate) fn set_gains(&self, g: &[f32; 7]) {
        for (a, v) in self.gains.iter().zip(g) {
            a.store(*v);
        }
    }
}
