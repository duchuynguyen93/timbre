//! Thư mục dữ liệu cục bộ của Timbre.

use std::path::PathBuf;

/// `%LOCALAPPDATA%\Timbre` trên Windows (macOS khi dev: `~/Library/Application Support/Timbre`).
pub fn local_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Timbre")
}
