//! Mở một chương trình với quyền quản trị (UAC). Không chờ nó kết thúc, không truyền tham số.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::run_elevated;

#[cfg(not(windows))]
mod unported;
#[cfg(not(windows))]
pub use unported::run_elevated;
