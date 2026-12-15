//! Mọi chuỗi giao diện (tiếng Việt) nằm ở đây. Thêm ngôn ngữ khác = thêm một bản của file này.

use timbre_engine::EngineError;

pub const APP_NAME: &str = "Timbre";
pub const WINDOW_TITLE: &str = "Timbre";

// Đơn vị
pub const UNIT_SEMITONE: &str = "bán cung";

// Thanh trên cùng
pub const VOICE_ON: &str = "Đổi giọng: BẬT";
pub const VOICE_OFF: &str = "Đổi giọng: TẮT";
pub const AB_LABEL: &str = "Nghe giọng gốc (A/B)";
pub const METER_IN: &str = "Vào";
pub const METER_OUT: &str = "Ra";
pub const LATENCY_OFF: &str = "Độ trễ: —";

pub fn latency_chip(ms: f32) -> String {
    format!("Độ trễ ~{ms:.0} ms")
}

pub fn xrun_chip(n: u64) -> String {
    format!("Xrun {n}")
}

// Tab
pub const TAB_VOICE: &str = "Giọng";
pub const TAB_MIC: &str = "Mic không dây";
pub const TAB_DEVICES: &str = "Thiết bị";

// Tab Giọng
pub const GROUP_BASIC: &str = "Cơ bản";
pub const GROUP_STYLE: &str = "Phong cách";
pub const GROUP_EFFECT: &str = "Hiệu ứng";
pub const GROUP_USER: &str = "Của tôi";
pub const NO_USER_PRESETS: &str =
    "Chưa có preset riêng. Chỉnh giọng rồi bấm “Lưu thành preset của tôi”.";
pub const MODIFIED_CHIP: &str = "Đã chỉnh";
pub const BTN_RESTORE: &str = "Khôi phục preset";
pub const BTN_SAVE_PRESET: &str = "Lưu thành preset của tôi";
pub const BTN_RENAME: &str = "Đổi tên";
pub const BTN_DELETE: &str = "Xoá";
pub const CARD_PITCH: &str = "Cao độ & formant";
pub const CARD_CHARACTER: &str = "Chất giọng";
pub const CARD_TONE: &str = "Âm sắc";
pub const CARD_SPACE: &str = "Không gian";
pub const CARD_OUTPUT: &str = "Đầu ra";
pub const WALKIE: &str = "Bộ đàm";
pub const WALKIE_HINT: &str = "Băng hẹp, méo nhẹ, có nhiễu";
pub const PRESET_HINT_TUNE: &str =
    "Chọn một preset rồi chỉnh thêm; chấm màu là chỗ khác preset gốc.";

pub fn knob_label(k: crate::knobs::Knob) -> &'static str {
    use crate::knobs::Knob::*;
    match k {
        Pitch => "Cao độ",
        Formant => "Formant",
        Jitter => "Run giọng",
        TremoloRate => "Rung tần số",
        TremoloDepth => "Độ sâu rung",
        Breath => "Hơi thở",
        RobotMix => "Robot",
        RobotFreq => "Tần số robot",
        Drive => "Méo",
        EqLow => "Trầm",
        EqMid => "Trung",
        EqMidHz => "Tần số trung",
        EqHigh => "Bổng",
        ReverbMix => "Vang",
        ReverbSize => "Kích thước phòng",
        Compress => "Nén",
        OutputGain => "Âm lượng ra",
        InputGain => "Gain mic",
        DenoiseMix => "Mức lọc ồn",
        ClearAmount => "Mức phục hồi",
        NasalCut => "Cắt âm mũi",
        MudCut => "Cắt âm đục",
        Presence => "Độ rõ (presence)",
        Air => "Độ thoáng (air)",
    }
}

// Dialog preset
pub const DLG_SAVE_TITLE: &str = "Lưu thành preset của tôi";
pub const DLG_SAVE_BODY: &str =
    "Đặt tên cho preset. Cài đặt mic (Clear Mic, lọc ồn, gain) không nằm trong preset.";
pub const DLG_SAVE_ACTION: &str = "Lưu preset";
pub const DLG_RENAME_TITLE: &str = "Đổi tên preset";
pub const DLG_RENAME_ACTION: &str = "Đổi tên";
pub const DLG_NAME_PLACEHOLDER: &str = "Tên preset";
pub const DLG_DELETE_TITLE: &str = "Xoá preset";
pub const DLG_DELETE_ACTION: &str = "Xoá preset";
pub const DLG_CANCEL: &str = "Huỷ";

pub fn dlg_delete_body(name: &str) -> String {
    format!("Xoá “{name}”? Việc này không hoàn tác được.")
}

pub fn untitled_preset_error() -> &'static str {
    "Hãy đặt tên cho preset."
}

pub fn preset_io_error(e: &std::io::Error) -> String {
    format!("Không ghi được preset: {e}. Kiểm tra quyền ghi thư mục cấu hình.")
}

// Tab Mic
pub const MIC_CARD_STATUS: &str = "Mic đang dùng";
pub const MIC_DEFAULT_NAME: &str = "Mic mặc định của hệ thống";
pub const MIC_NOT_FOUND: &str = "Chưa thấy mic nào";
pub const LABEL_NATIVE_RATE: &str = "Tần số gốc";
pub const LABEL_DETECTED_CUTOFF: &str = "Cắt dò được";
pub const LABEL_USED_CUTOFF: &str = "Cắt đang dùng";
pub const NO_DATA: &str = "—";
pub const DETECT_NEEDS_ENGINE: &str = "cần bật đổi giọng và nói vài câu";
pub const CUTOFF_OFF: &str = "không dùng";
pub const CARD_CLEAR: &str = "Clear Mic";
pub const CLEAR_SWITCH: &str = "Clear Mic";
pub const CLEAR_SWITCH_HINT: &str = "Làm rõ giọng của mic băng hẹp";
pub const SOURCE_LABEL: &str = "Nguồn băng thông";
pub const SOURCE_AUTO: &str = "Tự động";
pub const SOURCE_NARROW: &str = "Bluetooth 8 kHz";
pub const SOURCE_WIDE: &str = "Bluetooth 16 kHz";
pub const SOURCE_FULL: &str = "Băng rộng";
pub const CARD_DENOISE: &str = "Lọc ồn & gain";
pub const DENOISE_SWITCH: &str = "Lọc ồn";
pub const DENOISE_HINT: &str = "Giảm tiếng quạt, bàn phím, ồn nền";
pub const CARD_CALIBRATE: &str = "Hiệu chỉnh tự động";
pub const CALIBRATE_BTN: &str = "Hiệu chỉnh tự động (đọc 5 giây)";
pub const CALIBRATE_CANCEL: &str = "Dừng hiệu chỉnh";
pub const CALIBRATE_RESET: &str = "Bỏ hiệu chỉnh";
pub const CALIBRATE_HINT: &str = "Bấm rồi nói liên tục khoảng 5 giây, ví dụ đọc một đoạn văn. Timbre đo phổ giọng của bạn và chỉnh 7 băng EQ cho cân.";
pub const CALIBRATE_NEEDS_ENGINE: &str = "Bật “Đổi giọng” ở thanh trên để hiệu chỉnh.";
pub const CALIBRATE_WAITING: &str = "Đang bắt đầu…";
pub const CALIBRATE_FAILED: &str = "Chưa nghe đủ tiếng nói, thử lại và nói liên tục.";
pub const CALIBRATE_DONE: &str = "Đã hiệu chỉnh. Gain từng băng (dB):";
pub const CALIBRATE_RESET_DONE: &str = "Chưa hiệu chỉnh (các băng ở 0 dB).";
pub const GAIN_BAND_LABELS: [&str; 7] = ["125", "250", "500", "1k", "2k", "4k", "8k"];
pub const BANNER_SUGGEST_CLEAR: &str =
    "Mic này đang ở chế độ Bluetooth Hands-Free nên nghe nghẹn. Bật Clear Mic để rõ hơn.";
pub const BANNER_SUGGEST_ACTION: &str = "Bật Clear Mic";

pub fn bluetooth_card_line(khz: f32) -> String {
    format!("Bluetooth Hands-Free — băng thông ~{khz:.0} kHz")
}

pub fn rate_text(hz: u32) -> String {
    if hz == 0 {
        NO_DATA.to_owned()
    } else {
        format!("{:.1} kHz", hz as f32 / 1000.0)
    }
}

pub fn cutoff_text(hz: f32) -> String {
    if hz > 0.0 {
        format!("{:.1} kHz", hz / 1000.0)
    } else {
        NO_DATA.to_owned()
    }
}

pub const WHY_TITLE: &str = "Vì sao mic Bluetooth nghe nghẹn?";
pub const WHY_BULLETS: [&str; 4] = [
    "Khi bật mic, tai nghe Bluetooth chuyển sang chế độ Hands-Free (HFP): mic chỉ còn 8 hoặc 16 kHz, mất dải trên 4 kHz nên phụ âm s, x, ch, th bị mờ và giọng nghe như nghẹt mũi.",
    "Tai nghe dùng dongle 2.4 GHz riêng (như Corsair HS80) không đi qua HFP nên không bị.",
    "Phần mềm không khôi phục được thông tin đã mất. Clear Mic chỉ làm rõ hơn hẳn: bớt âm mũi và âm đục, tổng hợp lại dải cao, lọc ồn. Dùng nút A/B để tự nghe khác biệt.",
    "Mẹo: tai nghe LE Audio (LC3) trên Windows 11 có băng rộng hơn; hoặc dùng mic khác (laptop, webcam) để tai nghe giữ chất lượng nghe.",
];

// Tab Thiết bị
pub const CARD_INPUT: &str = "Mic";
pub const CARD_OUTPUT_DEV: &str = "Đầu ra mic ảo";
pub const CARD_MONITOR: &str = "Nghe lại";
pub const CARD_LATENCY: &str = "Chế độ độ trễ";
pub const CARD_CABLE: &str = "Mic ảo (VB-Cable)";
pub const DEVICE_DEFAULT: &str = "Mặc định của hệ thống";
pub const DEVICE_MISSING: &str = "Không thấy thiết bị này";
pub const DEVICE_AUTO_OUTPUT: &str = "Tự chọn (cáp ảo nếu có)";
pub fn default_device_hint(rate: &str) -> String {
    format!("mặc định · {rate}")
}
pub const BTN_REFRESH: &str = "Làm mới danh sách";
pub const MONITOR_SWITCH: &str = "Nghe lại giọng đã đổi";
pub const MONITOR_HINT: &str = "Phát giọng đã đổi ra thiết bị bên dưới để tự nghe";
pub const MONITOR_WARN: &str =
    "Dùng tai nghe để tránh hú: nếu phát ra loa, mic sẽ thu lại tiếng loa.";
pub const LATENCY_LOW: &str = "Thấp (~50 ms)";
pub const LATENCY_LOW_HINT: &str = "Phản hồi nhanh nhất; hạ giọng nam có thể lệch cao độ";
pub const LATENCY_BALANCED: &str = "Cân bằng (~80 ms)";
pub const LATENCY_BALANCED_HINT: &str = "Khuyên dùng";
pub const LATENCY_QUALITY: &str = "Chất lượng (~140 ms)";
pub const LATENCY_QUALITY_HINT: &str = "Giọng mượt nhất, trễ rõ hơn";
pub const CABLE_FOUND_PREFIX: &str = "Đã thấy ";
pub const CABLE_FOUND_HOWTO: &str =
    "Trong Discord/Zalo/game chọn micro: CABLE Output (VB-Audio Virtual Cable)";
pub const CABLE_MISSING: &str = "Chưa thấy mic ảo. Timbre cần VB-Audio Virtual Cable (miễn phí) để đưa giọng vào Discord, Zalo, game:";
pub const CABLE_STEPS: [&str; 3] = [
    "1. Tải VB-Cable từ trang chủ, giải nén và chạy VBCABLE_Setup_x64.exe bằng quyền quản trị.",
    "2. Khởi động lại máy, rồi bấm “Làm mới danh sách” ở đây.",
    "3. Trong Discord/Zalo/game chọn micro là CABLE Output; đầu ra của Timbre là CABLE Input.",
];
pub const CABLE_OPEN_BTN: &str = "Mở trang tải VB-Cable";
pub const CABLE_URL: &str = "https://vb-audio.com/Cable/";
pub const CABLE_MAC_NOTE: &str = "Trên macOS, BlackHole đóng vai trò tương tự VB-Cable.";
pub const BLACKHOLE_BTN: &str = "Mở trang BlackHole";
pub const BLACKHOLE_URL: &str = "https://existential.audio/blackhole/";

// Cài mic ảo một nút (Windows)
pub const CABLE_MISSING_SHORT: &str = "Chưa thấy mic ảo. Timbre cần VB-Audio Virtual Cable (miễn phí) để đưa giọng vào Discord, Zalo, game.";
pub const CABLE_INSTALL_HINT: &str = "Timbre tải bộ cài chính thức của VB-Audio, kiểm tra rồi mở lên. Bạn tự bấm Install Driver trong cửa sổ của họ.";
pub const CABLE_INSTALL_BTN: &str = "Cài mic ảo (VB-Cable)";
pub const CABLE_RETRY_BTN: &str = "Thử lại";
pub const CABLE_CANCEL_BTN: &str = "Huỷ";
pub fn cable_downloading(done: u64, total: u64) -> String {
    format!(
        "Đang tải bộ cài chính thức của VB-Audio… {}%",
        cable_percent(done, total)
    )
}
/// Phần trăm đã tải, kẹp 0..=100.
pub fn cable_percent(done: u64, total: u64) -> u32 {
    if total == 0 {
        return 0;
    }
    (done.min(total) * 100 / total) as u32
}
pub const CABLE_LAUNCHING: &str =
    "Đang mở bộ cài của VB-Audio. Chọn Yes ở hộp xin quyền quản trị của Windows.";
pub const CABLE_LAUNCHED: &str =
    "Trong cửa sổ VB-Audio bấm Install Driver. Xong khởi động lại máy rồi mở lại Timbre.";
pub const CABLE_FAIL_NETWORK: &str =
    "Không tải được bộ cài (lỗi mạng). Kiểm tra kết nối rồi bấm Thử lại.";
pub const CABLE_FAIL_HASH: &str = "File tải về không khớp bản đã kiểm tra nên Timbre không chạy nó. Bấm Thử lại, hoặc tải từ trang của VB-Audio.";
pub const CABLE_FAIL_UAC: &str =
    "Cần quyền quản trị để cài driver. Bấm Thử lại rồi chọn Yes ở hộp xin quyền.";
pub const CABLE_FAIL_OTHER: &str =
    "Không chuẩn bị được bộ cài. Bấm Thử lại, hoặc tải từ trang của VB-Audio.";
pub const CABLE_CREDIT: &str = "VB-CABLE là phần mềm donationware của VB-Audio (vb-cable.com). Thấy hữu ích thì ủng hộ tác giả.";
pub const BANNER_NO_CABLE: &str = "Chưa có mic ảo nên Discord/Zalo chưa nhận được giọng đã đổi.";
pub const BANNER_NO_CABLE_ACTION: &str = "Cài ngay";

// Thông báo
pub const SETTINGS_SAVE_FAILED: &str =
    "Không lưu được cài đặt. Kiểm tra quyền ghi thư mục cấu hình.";
pub const ENGINE_BUSY: &str = "Không bật được đổi giọng. Thử lại sau vài giây.";

fn dev_kind(kind: &str) -> &'static str {
    if kind == "input" { "mic" } else { "đầu ra" }
}

/// Lỗi khởi động engine, đổi sang lời dễ hiểu (chi tiết kỹ thuật chỉ vào log).
pub fn engine_error(e: &EngineError) -> String {
    match e {
        EngineError::NoDefaultDevice(kind) => format!(
            "Hệ thống chưa có {} mặc định. Cắm thiết bị rồi bấm “Làm mới danh sách” ở tab Thiết bị.",
            dev_kind(kind)
        ),
        EngineError::DeviceNotFound { kind, name } => format!(
            "Không thấy {} “{name}”, có thể đã bị rút ra. Chọn lại ở tab Thiết bị.",
            dev_kind(kind)
        ),
        EngineError::DeviceConfig { kind, name, .. }
        | EngineError::UnsupportedFormat { kind, name, .. }
        | EngineError::BuildStream { kind, name, .. }
        | EngineError::PlayStream { kind, name, .. } => format!(
            "Không mở được {} “{name}”. Có thể ứng dụng khác đang dùng độc quyền, hoặc Windows chưa cho phép ứng dụng truy cập micro (Cài đặt > Quyền riêng tư > Micro).",
            dev_kind(kind)
        ),
        EngineError::Resampler(_) | EngineError::HostThread(_) => ENGINE_BUSY.to_owned(),
    }
}

// Trạng thái kết nối + khay
pub const VOICE_STARTING: &str = "Đang khởi động…";
pub const CHIP_WAITING: &str = "Đang chờ thiết bị…";

pub fn tray_labels() -> timbre_platform::tray::TrayLabels {
    timbre_platform::tray::TrayLabels {
        tooltip: "Timbre".to_owned(),
        voice_toggle: "Đổi giọng: Bật/Tắt".to_owned(),
        favorites: "Preset yêu thích".to_owned(),
        no_favorites: "Chưa có preset yêu thích".to_owned(),
        open: "Mở Timbre".to_owned(),
        quit: "Thoát".to_owned(),
    }
}

// Đóng cửa sổ lần đầu
pub const DLG_TRAY_TITLE: &str = "Timbre vẫn chạy ở khay hệ thống";
pub const DLG_TRAY_BODY: &str = "Đóng cửa sổ chỉ ẩn Timbre xuống khay hệ thống để đổi giọng không bị ngắt. Bấm icon ở khay để mở lại; muốn thoát hẳn thì chọn “Thoát” trong menu khay, hoặc bật “Đóng cửa sổ là thoát hẳn” ở tab Cài đặt.";
pub const DLG_TRAY_STAY: &str = "Ở lại";
pub const DLG_TRAY_ACTION: &str = "Ẩn xuống khay";

// Preset yêu thích
pub const FAV_FULL: &str = "Đã đủ 9 preset yêu thích. Bỏ bớt một preset rồi thêm lại.";

// Tab Cài đặt
pub const TAB_SETTINGS: &str = "Cài đặt";
pub const CARD_BACKGROUND: &str = "Chạy nền";
pub const AUTOSTART: &str = "Khởi động cùng Windows";
pub const AUTOSTART_HINT: &str = "Mở thẳng xuống khay khi đăng nhập, không hiện cửa sổ.";
pub const AUTOSTART_FAILED: &str =
    "Không đổi được khởi động cùng Windows. Kiểm tra quyền ghi thư mục Startup của bạn.";
pub const AUTO_VOICE: &str = "Tự bật đổi giọng khi khởi động";
pub const AUTO_VOICE_HINT: &str = "Nhớ trạng thái BẬT của lần trước và bật lại khi mở Timbre.";
pub const CLOSE_TO_EXIT: &str = "Đóng cửa sổ là thoát hẳn";
pub const CLOSE_TO_EXIT_HINT: &str = "Tắt: nút X chỉ ẩn Timbre xuống khay hệ thống.";
pub const CARD_HOTKEYS: &str = "Phím tắt";
pub const HOTKEY_HINT: &str = "Phím tắt chạy cả khi đang chơi game. Game mở bằng quyền quản trị có thể chặn chúng. Esc để huỷ khi đang ghi.";
pub const HOTKEY_TOGGLE_VOICE: &str = "Bật/tắt đổi giọng";
pub const HOTKEY_TOGGLE_BYPASS: &str = "Nghe giọng gốc (A/B)";
pub const HOTKEY_FAVORITES: &str = "Preset yêu thích 1–9";
pub const HOTKEY_UNSET: &str = "Chưa gán";
pub const HOTKEY_CAPTURING: &str = "Bấm tổ hợp phím…";
pub const HOTKEY_NEEDS_MOD: &str = "Cần giữ Ctrl, Alt hoặc Win cùng một phím khác.";
pub const HOTKEY_NEEDS_DIGIT: &str = "Giữ phím bổ trợ rồi bấm một số từ 1 đến 9.";
pub const HOTKEY_IN_USE: &str = "Tổ hợp này đang bị chương trình khác dùng. Chọn tổ hợp khác.";
pub const HOTKEY_UNSUPPORTED: &str = "Hệ điều hành này chưa hỗ trợ phím tắt toàn cục.";

pub fn hotkey_favorites_value(mods: &str) -> String {
    format!("{mods}+1…9")
}

#[cfg(test)]
mod cable_tests {
    use super::*;

    #[test]
    fn percent_is_clamped() {
        assert_eq!(cable_percent(0, 0), 0);
        assert_eq!(cable_percent(50, 100), 50);
        assert_eq!(cable_percent(500, 100), 100);
    }
}
