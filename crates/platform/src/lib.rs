//! timbre-platform: mọi lời gọi hệ điều hành và mạng của Timbre. Không phụ thuộc GPUI.
//!
//! App gọi qua facade ở đây; phần chỉ có trên Windows nằm sau `cfg(windows)`, OS khác dùng bản
//! đứng thế (trả `Unsupported` hoặc không làm gì). Khay và phím tắt có thêm bản thật cho macOS để dev.

pub mod autostart;
pub mod cable;
mod download;
pub mod elevate;
pub mod hotkey;
pub mod instance;
pub mod main_window;
pub mod paths;
pub mod tray;
pub mod update;

pub use cable::CableError;
