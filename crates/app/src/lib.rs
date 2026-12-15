//! timbre: app GPUI đổi giọng mic thời gian thực. `main.rs` chỉ gọi [`run`] để test dùng chung code.
#![recursion_limit = "256"]

mod app;
mod assets;
mod bridge;
mod cable_install;
mod demo;
mod files;
mod knobs;
mod logging;
mod meters;
mod presets;
mod settings;
mod texts;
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

pub fn run() -> ExitCode {
    logging::init();
    log::info!("Timbre {} khởi động", env!("CARGO_PKG_VERSION"));
    let saved = settings::Settings::load(&files::config_dir().join("settings.json")).window;

    gpui_kit::application()
        .with_assets(assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            load_fonts(cx);
            theme::apply(cx);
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
                ..TitleBar::window_options()
            };
            let opened = gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| app::TimbreApp::new(window, cx))
            });
            if let Err(e) = opened {
                log::error!("không mở được cửa sổ: {e}");
                cx.quit();
                return;
            }
            cx.activate(true);
        });
    ExitCode::SUCCESS
}
