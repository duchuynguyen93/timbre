//! Chế độ minh hoạ cho dev (`TIMBRE_DEMO=1`): thiết bị và số đo giả để chụp màn hình mà không
//! mở mic, không ghi cài đặt. Không có tác dụng khi biến môi trường không đặt.

use timbre_dsp::{BandSource, ChainParams};
use timbre_engine::{DeviceInfo, EngineStats};

use crate::app::TimbreApp;
use crate::cable_install::{CableFail, CableUi};
use crate::link::Phase;
use crate::settings::{LangPref, ThemePref};

pub fn enabled() -> bool {
    std::env::var_os("TIMBRE_DEMO").is_some()
}

/// `TIMBRE_DEMO_STATE=waiting|starting` (cùng `TIMBRE_DEMO=1`): chụp trạng thái kết nối khác "đang chạy".
pub fn phase() -> Phase {
    match std::env::var("TIMBRE_DEMO_STATE").as_deref() {
        Ok("waiting") => Phase::Waiting,
        Ok("starting") => Phase::Starting,
        Ok("off") => Phase::Off,
        _ => Phase::Running,
    }
}

/// `TIMBRE_DEMO_UPDATE=1` (cùng `TIMBRE_DEMO=1`): hiện banner "Có Timbre ..." không gọi mạng.
pub fn update_banner() -> bool {
    enabled() && std::env::var_os("TIMBRE_DEMO_UPDATE").is_some()
}

/// `TIMBRE_DEMO_SCROLL=bottom`: cuộn tab Cài đặt xuống cuối (để chụp thẻ "Cập nhật").
pub fn scroll_to_bottom() -> bool {
    std::env::var("TIMBRE_DEMO_SCROLL").as_deref() == Ok("bottom")
}

/// Bản giả cho banner minh hoạ.
pub fn release() -> timbre_platform::update::Release {
    timbre_platform::update::Release {
        version: "0.2.0".to_owned(),
        url: timbre_platform::update::RELEASES_PAGE.to_owned(),
    }
}

pub const HFP_MIC: &str = "Headset Microphone (Bluetooth Hands-Free)";

fn dev(name: &str, rate: u32, is_default: bool) -> DeviceInfo {
    DeviceInfo {
        name: name.to_owned(),
        default_rate: rate,
        channels: 1,
        is_default,
    }
}

/// `TIMBRE_DEMO_CABLE=missing|downloading|launched|failed|failed-hash|failed-uac`: giả lập nhánh Windows
/// khi chưa có VB-Cable để chụp từng trạng thái cài mà không tải thật.
pub fn cable_mode() -> Option<CableUi> {
    if !enabled() {
        return None;
    }
    match std::env::var("TIMBRE_DEMO_CABLE").ok()?.as_str() {
        "missing" => Some(CableUi::Idle),
        "downloading" => Some(CableUi::Downloading {
            done: timbre_platform::cable::PACK_SIZE * 42 / 100 + 1,
            total: timbre_platform::cable::PACK_SIZE,
        }),
        "launched" => Some(CableUi::Launched),
        "failed" => Some(CableUi::Failed(CableFail::Network)),
        "failed-hash" => Some(CableUi::Failed(CableFail::Mismatch)),
        "failed-uac" => Some(CableUi::Failed(CableFail::Declined)),
        _ => None,
    }
}

/// `with_cable = false` bỏ cáp ảo khỏi danh sách đầu ra (để thấy thẻ "chưa có mic ảo").
pub fn devices(with_cable: bool) -> (Vec<DeviceInfo>, Vec<DeviceInfo>) {
    let mut outputs = vec![
        dev("Speakers (Realtek Audio)", 48_000, true),
        dev("Headphones (USB Audio)", 48_000, false),
    ];
    if with_cable {
        outputs.push(dev("CABLE Input (VB-Audio Virtual Cable)", 48_000, false));
    }
    (
        vec![
            dev(HFP_MIC, 16_000, true),
            dev("Microphone (USB Audio)", 48_000, false),
            dev("Webcam Microphone", 48_000, false),
        ],
        outputs,
    )
}

pub fn stats() -> EngineStats {
    EngineStats {
        in_peak: 0.0,
        out_peak: 0.0,
        input_rate: 16_000,
        output_rate: 48_000,
        monitor_rate: None,
        fill_ms: 40.0,
        xruns: 2,
        dropped: 0,
        est_latency_ms: 84.0,
        running: true,
        error: None,
    }
}

/// Đặt trạng thái minh hoạ trước khi dựng slider.
pub fn apply_settings(app: &mut TimbreApp) {
    // `TIMBRE_LANG=vi|en`, `TIMBRE_THEME=light|dark` để chụp màn hình từng biến thể.
    match std::env::var("TIMBRE_LANG").as_deref() {
        Ok("vi") => app.settings.language = LangPref::Vi,
        Ok("en") => app.settings.language = LangPref::En,
        _ => {}
    }
    match std::env::var("TIMBRE_THEME").as_deref() {
        Ok("light") => app.settings.theme = ThemePref::Light,
        Ok("dark") => app.settings.theme = ThemePref::Dark,
        _ => {}
    }
    app.settings.preset_id = "female".to_owned();
    app.voice = ChainParams {
        breath: 0.2,
        ..app
            .presets
            .iter()
            .find(|p| p.id == "female")
            .map(|p| p.params)
            .unwrap_or_default()
    };
    app.settings.input = Some(HFP_MIC.to_owned());
    app.settings.mic.clear.source = BandSource::Narrow4k;
    app.settings.mic.clear.eq_gains_db = [1.5, 0.5, -1.0, -2.5, 1.0, 3.0, 4.0];
    app.settings.mic.denoise = true;
    // Ngôi sao yêu thích trên vài preset (id dựng sẵn) để chụp màn hình.
    app.settings.favorites = ["female", "natural"]
        .iter()
        .filter(|id| app.presets.iter().any(|p| p.id == **id))
        .map(|id| (*id).to_owned())
        .collect();
}
