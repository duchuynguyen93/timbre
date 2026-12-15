//! `ShellExecuteExW` với verb "runas": Windows tự hiện hộp UAC rồi mở chương trình.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::UI::Shell::{SHELLEXECUTEINFOW, ShellExecuteExW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::cable::CableError;

/// Người dùng bấm "No" ở hộp UAC.
const ERROR_CANCELLED: u32 = 1223;

/// Chuỗi UTF-16 kết thúc bằng NUL.
fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

pub fn run_elevated(exe: &Path) -> Result<(), CableError> {
    let file = wide(exe.as_os_str());
    let verb = wide(std::ffi::OsStr::new("runas"));
    let dir = exe.parent().map(|d| wide(d.as_os_str()));

    // SAFETY: SHELLEXECUTEINFOW là struct C thuần; toàn 0 là giá trị hợp lệ (con trỏ null, số 0).
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = std::ptr::null();
    info.lpDirectory = dir.as_ref().map_or(std::ptr::null(), |d| d.as_ptr());
    info.nShow = SW_SHOWNORMAL;

    // SAFETY: `info` khởi tạo đầy đủ, `cbSize` đúng; các con trỏ chuỗi trỏ vào `file`, `verb`, `dir`
    // còn sống đến hết lời gọi này.
    let ok = unsafe { ShellExecuteExW(&mut info) };
    if ok != 0 {
        return Ok(());
    }
    // SAFETY: GetLastError chỉ đọc mã lỗi của luồng hiện tại, gọi ngay sau lời gọi lỗi.
    let code = unsafe { GetLastError() };
    if code == ERROR_CANCELLED {
        Err(CableError::ElevationDeclined)
    } else {
        Err(CableError::Io(std::io::Error::from_raw_os_error(
            i32::try_from(code).unwrap_or(i32::MAX),
        )))
    }
}
