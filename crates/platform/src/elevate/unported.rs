//! Bản đứng thế cho hệ điều hành chưa port: luôn trả `Unsupported`.

use std::path::Path;

use crate::cable::CableError;

pub fn run_elevated(_exe: &Path) -> Result<(), CableError> {
    Err(CableError::Unsupported)
}
