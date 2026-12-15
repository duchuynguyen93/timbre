//! timbre-platform: mọi lời gọi hệ điều hành và mạng của Timbre. Không phụ thuộc GPUI.
//!
//! App gọi qua facade ở đây; phần chỉ có trên Windows nằm sau `cfg(windows)`, OS khác dùng bản
//! đứng thế trả [`CableError::Unsupported`].

pub mod cable;
pub mod elevate;
pub mod paths;

pub use cable::CableError;
