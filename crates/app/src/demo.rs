//! Chế độ minh hoạ cho dev (`TIMBRE_DEMO=1`): thiết bị và số đo giả để chụp màn hình mà không
//! mở mic, không ghi cài đặt. Không có tác dụng khi biến môi trường không đặt.

use std::sync::Arc;

use timbre_dsp::{BandSource, ChainParams, DenoiseEngine};
use timbre_engine::{DeviceInfo, EngineStats, Route};

use crate::app::{RecUi, TimbreApp};
use crate::cable_install::{CableFail, CableUi};
use crate::link::Phase;
use crate::settings::{ClipEntry, LangPref, ThemePref};
use crate::soundboard::{ClipState, DecodeError};
use crate::update_install::{UpdateFail, UpdateUi};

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

/// `TIMBRE_DEMO_UPDATE=1|available|downloading|failed` (cùng `TIMBRE_DEMO=1`): hiện bản mới giả, không
/// gọi mạng, giả lập nhánh Windows có bộ cài tải được. `None` khi không đặt.
pub fn update_mode() -> Option<UpdateUi> {
    if !enabled() {
        return None;
    }
    match std::env::var("TIMBRE_DEMO_UPDATE").ok()?.as_str() {
        "downloading" => Some(UpdateUi::Downloading {
            done: DEMO_INSTALLER_SIZE * 42 / 100,
            total: DEMO_INSTALLER_SIZE,
        }),
        "failed" => Some(UpdateUi::Failed(UpdateFail::Network)),
        _ => Some(UpdateUi::Idle),
    }
}

const DEMO_INSTALLER_SIZE: u64 = 28 * 1024 * 1024;

/// `TIMBRE_DEMO_SCROLL=bottom`: cuộn tab Cài đặt xuống cuối (để chụp thẻ "Cập nhật").
pub fn scroll_to_bottom() -> bool {
    std::env::var("TIMBRE_DEMO_SCROLL").as_deref() == Ok("bottom")
}

/// Bản giả cho banner minh hoạ (cao hơn bản đang chạy).
pub fn release() -> timbre_platform::update::Release {
    timbre_platform::update::Release {
        version: "0.3.0".to_owned(),
        url: timbre_platform::update::RELEASES_PAGE.to_owned(),
        installer: Some(timbre_platform::update::Installer {
            url: "https://github.com/duchuynguyen93/timbre/releases/download/v0.3.0/Timbre-0.3.0-setup.exe"
                .to_owned(),
            size: DEMO_INSTALLER_SIZE,
            sha256: "0".repeat(64),
        }),
    }
}

pub const CABLE_OUTPUT: &str = "CABLE Output (VB-Audio Virtual Cable)";
pub const CABLE_INPUT: &str = "CABLE Input (VB-Audio Virtual Cable)";

/// `TIMBRE_DEMO_ROUTE=virtual_mic|silent|no_cable`: thẻ "Giọng của bạn đang đi" ở trạng thái cảnh báo
/// (mic ảo được chọn làm mic vào / mic im / đầu ra là loa vì chưa có cáp).
fn route_demo() -> Option<&'static str> {
    ["virtual_mic", "silent", "no_cable"]
        .into_iter()
        .find(|v| std::env::var("TIMBRE_DEMO_ROUTE").as_deref() == Ok(*v))
}

pub const HFP_MIC: &str = "Headset Microphone (Bluetooth Hands-Free)";
/// Receiver USB 2.4 GHz báo 48 kHz nhưng bên trong đã cắt dải.
pub const RECEIVER_MIC: &str = "Wireless Headset (USB 2.4 GHz)";

/// `TIMBRE_DEMO_NARROW=receiver`: mic 48 kHz mà cắt dò được chỉ ~7 kHz (nhánh không dựa vào tần số gốc).
fn receiver_demo() -> bool {
    std::env::var("TIMBRE_DEMO_NARROW").as_deref() == Ok("receiver")
}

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
            dev(HFP_MIC, 16_000, !receiver_demo()),
            dev(RECEIVER_MIC, 48_000, receiver_demo()),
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
        input_rate: if receiver_demo() { 48_000 } else { 16_000 },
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
    app.settings.input = Some(
        if route_demo() == Some("virtual_mic") {
            CABLE_OUTPUT
        } else if receiver_demo() {
            RECEIVER_MIC
        } else {
            HFP_MIC
        }
        .to_owned(),
    );
    // `TIMBRE_DEMO_DENOISE=strong|overload`: bộ lọc Tốt (overload: kèm chip máy yếu).
    if matches!(
        std::env::var("TIMBRE_DEMO_DENOISE").as_deref(),
        Ok("strong" | "overload")
    ) {
        app.settings.denoise_engine = DenoiseEngine::Strong;
    }
    if std::env::var_os("TIMBRE_DEMO_CLIPS").is_some() {
        app.settings.soundboard.clips = DEMO_CLIPS
            .iter()
            .enumerate()
            .map(|(i, (path, name, volume, hotkey))| ClipEntry {
                id: i as u32 + 1,
                path: (*path).to_owned(),
                name: (*name).to_owned(),
                volume: *volume,
                hotkey: (*hotkey).to_owned(),
            })
            .collect();
    }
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

/// (đường dẫn giả, tên, âm lượng, phím tắt) của `TIMBRE_DEMO_CLIPS=1`.
const DEMO_CLIPS: [(&str, &str, f32, &str); 5] = [
    ("demo/airhorn.mp3", "Airhorn", 0.8, "Ctrl+Alt+F1"),
    ("demo/applause.wav", "Applause", 0.6, "Ctrl+Alt+F2"),
    ("demo/sad-trombone.ogg", "Sad trombone", 1.0, ""),
    ("demo/rimshot.flac", "Rimshot", 0.7, "Ctrl+Alt+F4"),
    ("demo/missing-vine-boom.mp3", "Vine boom", 0.9, ""),
];

/// Trạng thái giải mã giả của clip demo (không đọc file).
pub fn clip_state(path: &str) -> ClipState {
    let secs = match path {
        "demo/airhorn.mp3" => 1.8,
        "demo/applause.wav" => 4.2,
        "demo/sad-trombone.ogg" => 2.6,
        "demo/rimshot.flac" => 0.9,
        _ => return ClipState::Failed(DecodeError::NotFound),
    };
    // Chỉ độ dài là hiện ra; không cần nội dung thật.
    ClipState::Ready(vec![0.0f32; (secs * 48_000.0) as usize].into())
}

/// Clip nào đang "phát" trong ảnh chụp.
pub fn clip_playing(path: &str) -> bool {
    path == "demo/applause.wav"
}

/// Trạng thái chạy giả sau khi app dựng xong: thu thử, cắt dò được, cảnh báo lọc ồn.
pub fn apply_runtime(app: &mut TimbreApp) {
    // `TIMBRE_DEMO_REC=recording|done`.
    match std::env::var("TIMBRE_DEMO_REC").as_deref() {
        Ok("recording") => app.rec_ui = RecUi::Recording(0.45),
        Ok("done") => {
            let clip: Arc<[f32]> = vec![0.0f32; 48_000].into();
            app.rec_ui = RecUi::Ready(clip, 48_000);
        }
        _ => {}
    }
    if receiver_demo() {
        app.cutoffs = (6_800.0, 6_800.0);
    }
    if app.running() {
        let mode = route_demo();
        app.route = Some(Route {
            input: app.settings.input.clone().unwrap_or_default(),
            output: if mode == Some("no_cable") {
                "Speakers (Realtek Audio)"
            } else {
                CABLE_INPUT
            }
            .to_owned(),
            monitor: None,
        });
        app.no_signal = mode == Some("silent");
    }
    app.denoise_overloaded = std::env::var("TIMBRE_DEMO_DENOISE").as_deref() == Ok("overload");
}
