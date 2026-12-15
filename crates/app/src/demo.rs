//! Chế độ minh hoạ cho dev (`TIMBRE_DEMO=1`): thiết bị và số đo giả để chụp màn hình mà không
//! mở mic, không ghi cài đặt. Không có tác dụng khi biến môi trường không đặt.

use timbre_dsp::{BandSource, ChainParams};
use timbre_engine::{DeviceInfo, EngineStats};

use crate::app::TimbreApp;

pub fn enabled() -> bool {
    std::env::var_os("TIMBRE_DEMO").is_some()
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

pub fn devices() -> (Vec<DeviceInfo>, Vec<DeviceInfo>) {
    (
        vec![
            dev(HFP_MIC, 16_000, true),
            dev("Microphone (USB Audio)", 48_000, false),
            dev("Webcam Microphone", 48_000, false),
        ],
        vec![
            dev("Speakers (Realtek Audio)", 48_000, true),
            dev("Headphones (USB Audio)", 48_000, false),
            dev("CABLE Input (VB-Audio Virtual Cable)", 48_000, false),
        ],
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
}
