//! timbre: app GPUI đổi giọng mic thời gian thực. `main.rs` chỉ gọi [`run`] để test dùng chung code.
#![recursion_limit = "512"]

mod app;
mod assets;
mod audition;
mod bridge;
mod cable_install;
mod demo;
mod files;
mod knobs;
mod link;
mod logging;
mod meters;
mod mic_info;
mod presets;
mod route;
mod settings;
mod soundboard;
mod texts;
mod transfer;
mod update_install;
mod view;

#[cfg(test)]
mod source_check;

use std::process::ExitCode;

use gpui_kit::component::TitleBar;
use gpui_kit::*;
use timbre_ui::theme;

/// Đăng ký font đóng gói; lỗi chỉ ghi log và GPUI dùng font hệ thống.
fn load_fonts(cx: &mut App) {
    for (name, bytes) in assets::FONTS {
        if let Err(e) = cx
            .text_system()
            .add_fonts(vec![std::borrow::Cow::Borrowed(bytes)])
        {
            log::warn!("không nạp được font {name}: {e}");
        }
    }
}

const DEFAULT_SIZE: (f32, f32) = (1120.0, 740.0);
const MIN_SIZE: (f32, f32) = (960.0, 640.0);

/// Tham số dòng lệnh `--background`: mở thẳng xuống khay (dùng bởi "Khởi động cùng Windows").
fn background_requested() -> bool {
    std::env::args().skip(1).any(|a| a == "--background")
}

pub fn run() -> ExitCode {
    logging::init();
    log::info!("Timbre {} khởi động", env!("CARGO_PKG_VERSION"));
    let background = background_requested();
    // Một phiên duy nhất: phiên hai báo phiên đầu hiện cửa sổ rồi thoát (khởi động nền thì im lặng).
    // Chế độ minh hoạ bỏ qua để chụp màn hình khi bản thật đang chạy.
    let guard = if demo::enabled() {
        None
    } else {
        match timbre_platform::instance::acquire(!background) {
            timbre_platform::instance::Instance::First(g) => Some(g),
            timbre_platform::instance::Instance::AlreadyRunning => {
                log::info!("Timbre đã chạy sẵn, thoát phiên này");
                return ExitCode::SUCCESS;
            }
        }
    };
    let loaded = settings::Settings::load(&files::config_dir().join("settings.json"));
    let saved = loaded.window;
    texts::set_lang(texts::resolve(loaded.language));

    gpui_kit::application()
        .with_assets(assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            load_fonts(cx);
            // Palette đúng được chọn lại trong `TimbreApp::new` khi đã có cửa sổ (đọc appearance của nó).
            theme::apply(cx, app::scheme_for(loaded.theme, cx.window_appearance()));
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let (w, h) = saved
                .map(|(w, h)| (w.max(MIN_SIZE.0), h.max(MIN_SIZE.1)))
                .unwrap_or(DEFAULT_SIZE);
            let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(texts::WINDOW_TITLE.into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(theme::S16, theme::S12)),
                }),
                window_min_size: Some(size(px(MIN_SIZE.0), px(MIN_SIZE.1))),
                // Khởi động nền: cửa sổ dựng sẵn nhưng chưa hiện, mở từ khay.
                show: !background,
                focus: !background,
                ..TitleBar::window_options()
            };
            let launch = app::Launch { background, guard };
            let opened = gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| app::TimbreApp::new(window, cx, launch))
            });
            if let Err(e) = opened {
                log::error!("không mở được cửa sổ: {e}");
                cx.quit();
                return;
            }
            if !background {
                cx.activate(true);
            }
        });
    ExitCode::SUCCESS
}
