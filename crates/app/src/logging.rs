//! Log ra file `%LOCALAPPDATA%\Timbre\timbre.log` (bản release không có console);
//! bản debug ghi cả ra stderr. File được cắt khi vượt 1 MB.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};

use crate::files;

const MAX_BYTES: u64 = 1_000_000;

struct Tee {
    file: Option<File>,
}

impl Write for Tee {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Some(f) = &mut self.file {
            let _ = f.write_all(buf);
        }
        if cfg!(debug_assertions) {
            let _ = io::stderr().write_all(buf);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(f) = &mut self.file {
            let _ = f.flush();
        }
        Ok(())
    }
}

pub fn init() {
    let dir = files::log_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("timbre.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
        let _ = File::create(&path);
    }
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .ok();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .target(env_logger::Target::Pipe(Box::new(Tee { file })))
        .init();
}
