//! Cập nhật một nút: tải bộ cài + kiểm SHA-256 + mở nó, chạy trên một thread nền. Tiến độ đi qua atomic,
//! kết quả cuối qua channel; timer của app đọc rồi `cx.notify()`. Mẫu giống `cable_install`.
//! Job tự giữ bản `Installer` của nó: banner có bị thay/đóng giữa chừng cũng không đổi thứ đang tải.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};

use timbre_platform::update::{self, Installer, UpdateError};

/// Lý do thất bại, đủ để chọn câu hướng dẫn (chi tiết kỹ thuật chỉ vào log).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateFail {
    Network,
    Mismatch,
    Other,
}

impl From<&UpdateError> for UpdateFail {
    fn from(e: &UpdateError) -> Self {
        match e {
            UpdateError::Network(_) | UpdateError::TooLarge => Self::Network,
            UpdateError::HashMismatch => Self::Mismatch,
            _ => Self::Other,
        }
    }
}

/// Trạng thái hiển thị của việc cập nhật.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateUi {
    Idle,
    Downloading {
        done: u64,
        total: u64,
    },
    /// Đã tải + kiểm xong, đang mở bộ cài; ngay sau đó app thoát.
    Installing,
    Failed(UpdateFail),
}

/// Kết quả một lần hỏi job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Poll {
    Running(UpdateUi),
    /// Bộ cài đã chạy: app phải lưu rồi thoát hẳn để nó ghi đè.
    Launched,
    /// Kết thúc không chạy được bộ cài (lỗi hoặc huỷ): bỏ job.
    Ended(UpdateUi),
}

pub struct UpdateJob {
    done: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
    installing: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    rx: mpsc::Receiver<Result<(), UpdateError>>,
}

impl UpdateJob {
    pub fn start(installer: Installer) -> std::io::Result<Self> {
        let done = Arc::new(AtomicU64::new(0));
        let total = Arc::new(AtomicU64::new(installer.size));
        let installing = Arc::new(AtomicBool::new(false));
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let (d, t, i, c) = (
            Arc::clone(&done),
            Arc::clone(&total),
            Arc::clone(&installing),
            Arc::clone(&cancel),
        );
        std::thread::Builder::new()
            .name("update-install".into())
            .spawn(move || {
                let progress = |done: u64, total: u64| {
                    d.store(done, Ordering::Relaxed);
                    t.store(total, Ordering::Relaxed);
                };
                let result =
                    update::download_installer(&installer, &progress, &c).and_then(|path| {
                        // Huỷ sau khi tải xong nhưng trước khi chạy vẫn dừng được.
                        if c.load(Ordering::Relaxed) {
                            return Err(UpdateError::Cancelled);
                        }
                        i.store(true, Ordering::Relaxed);
                        update::launch_installer(&path, &installer.sha256)
                    });
                let _ = tx.send(result);
            })?;
        Ok(Self {
            done,
            total,
            installing,
            cancel,
            rx,
        })
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn poll(&self) -> Poll {
        match self.rx.try_recv() {
            Ok(Ok(())) => Poll::Launched,
            Ok(Err(UpdateError::Cancelled)) => Poll::Ended(UpdateUi::Idle),
            Ok(Err(e)) => {
                log::warn!("cập nhật thất bại: {e}");
                Poll::Ended(UpdateUi::Failed(UpdateFail::from(&e)))
            }
            Err(mpsc::TryRecvError::Empty) => {
                Poll::Running(if self.installing.load(Ordering::Relaxed) {
                    UpdateUi::Installing
                } else {
                    UpdateUi::Downloading {
                        done: self.done.load(Ordering::Relaxed),
                        total: self.total.load(Ordering::Relaxed),
                    }
                })
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                log::warn!("thread cập nhật dừng đột ngột");
                Poll::Ended(UpdateUi::Failed(UpdateFail::Other))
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
            UpdateFail::from(&UpdateError::Network("x".into())),
            UpdateFail::Network
        );
        assert_eq!(
            UpdateFail::from(&UpdateError::TooLarge),
            UpdateFail::Network
        );
        assert_eq!(
            UpdateFail::from(&UpdateError::HashMismatch),
            UpdateFail::Mismatch
        );
        assert_eq!(
            UpdateFail::from(&UpdateError::Unsupported),
            UpdateFail::Other
        );
    }
}
