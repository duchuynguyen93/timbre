//! Cài mic ảo một nút: chạy `timbre_platform::cable::prepare` + mở bộ cài gốc trên một thread nền.
//! Tiến độ đi qua atomic, kết quả cuối qua channel; timer của app đọc rồi `cx.notify()`.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};

use timbre_platform::{CableError, cable};

/// Lý do thất bại, đủ để chọn câu hướng dẫn (chi tiết kỹ thuật chỉ vào log).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CableFail {
    Network,
    Mismatch,
    Declined,
    Other,
}

impl From<&CableError> for CableFail {
    fn from(e: &CableError) -> Self {
        match e {
            CableError::Network(_) | CableError::TooLarge => Self::Network,
            CableError::HashMismatch => Self::Mismatch,
            CableError::ElevationDeclined => Self::Declined,
            _ => Self::Other,
        }
    }
}

/// Trạng thái hiển thị của việc cài mic ảo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CableUi {
    Idle,
    Downloading {
        done: u64,
        total: u64,
    },
    /// Đã chuẩn bị xong, chờ người dùng đồng ý hộp UAC.
    Launching,
    Launched,
    Failed(CableFail),
}

pub struct CableJob {
    done: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
    launching: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    rx: mpsc::Receiver<Result<(), CableError>>,
}

impl CableJob {
    pub fn start() -> std::io::Result<Self> {
        let done = Arc::new(AtomicU64::new(0));
        let total = Arc::new(AtomicU64::new(cable::PACK_SIZE));
        let launching = Arc::new(AtomicBool::new(false));
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let (d, t, l, c) = (
            Arc::clone(&done),
            Arc::clone(&total),
            Arc::clone(&launching),
            Arc::clone(&cancel),
        );
        std::thread::Builder::new()
            .name("cable-install".into())
            .spawn(move || {
                let progress = |done: u64, total: u64| {
                    d.store(done, Ordering::Relaxed);
                    t.store(total, Ordering::Relaxed);
                };
                let result = cable::prepare(&progress, &c).and_then(|setup| {
                    l.store(true, Ordering::Relaxed);
                    cable::launch(&setup)
                });
                let _ = tx.send(result);
            })?;
        Ok(Self {
            done,
            total,
            launching,
            cancel,
            rx,
        })
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Trạng thái hiện tại; `true` khi job đã xong (kết quả cuối) và nên bỏ.
    pub fn poll(&self) -> (CableUi, bool) {
        match self.rx.try_recv() {
            Ok(Ok(())) => (CableUi::Launched, true),
            Ok(Err(CableError::Cancelled)) => (CableUi::Idle, true),
            Ok(Err(e)) => {
                log::warn!("cài VB-Cable thất bại: {e}");
                (CableUi::Failed(CableFail::from(&e)), true)
            }
            Err(mpsc::TryRecvError::Empty) => {
                let ui = if self.launching.load(Ordering::Relaxed) {
                    CableUi::Launching
                } else {
                    CableUi::Downloading {
                        done: self.done.load(Ordering::Relaxed),
                        total: self.total.load(Ordering::Relaxed),
                    }
                };
                (ui, false)
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                log::warn!("thread cài VB-Cable dừng đột ngột");
                (CableUi::Failed(CableFail::Other), true)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_map_to_guidance() {
        assert_eq!(
            CableFail::from(&CableError::Network("x".into())),
            CableFail::Network
        );
        assert_eq!(
            CableFail::from(&CableError::HashMismatch),
            CableFail::Mismatch
        );
        assert_eq!(
            CableFail::from(&CableError::ElevationDeclined),
            CableFail::Declined
        );
        assert_eq!(CableFail::from(&CableError::SetupMissing), CableFail::Other);
    }
}
