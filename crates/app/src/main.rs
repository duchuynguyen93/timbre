// Bản release Windows là GUI exe: không hiện cửa sổ console.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    timbre::run()
}
