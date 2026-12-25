//! Mọi chuỗi giao diện nằm ở đây, hai ngôn ngữ (tiếng Việt, English).
//!
//! Chuỗi tĩnh khai báo một lần trong `strings!` với CẢ HAI bản: thiếu bản dịch thì macro không khớp
//! và build lỗi. Chuỗi có tham số là hàm `match` trên [`Lang`] (không có nhánh `_`), thêm ngôn ngữ
//! mới thì compiler chỉ ra từng chỗ phải dịch. Ngôn ngữ hiện hành là một biến toàn cục: `render` chỉ
//! gọi `texts::t().tên_chuỗi`, đổi ngôn ngữ là vẽ lại ngay.

use std::sync::atomic::{AtomicU8, Ordering};

use timbre_dsp::{Preset, PresetGroup};
use timbre_engine::{DeviceCause, EngineError};

use crate::route::RouteStatus;
use crate::settings::LangPref;
use crate::soundboard::DecodeError;

pub const APP_NAME: &str = "Timbre";
pub const WINDOW_TITLE: &str = "Timbre";
pub const NO_DATA: &str = "—";
pub const CABLE_URL: &str = "https://vb-audio.com/Cable/";
pub const BLACKHOLE_URL: &str = "https://existential.audio/blackhole/";
pub const GAIN_BAND_LABELS: [&str; 7] = ["125", "250", "500", "1k", "2k", "4k", "8k"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Vi,
    En,
}

static LANG: AtomicU8 = AtomicU8::new(0);

pub fn lang() -> Lang {
    if LANG.load(Ordering::Relaxed) == 1 {
        Lang::En
    } else {
        Lang::Vi
    }
}

pub fn set_lang(l: Lang) {
    LANG.store(u8::from(l == Lang::En), Ordering::Relaxed);
}

/// `vi*` → Tiếng Việt, mọi locale khác (hoặc không đọc được) → English.
pub fn lang_from_locale(locale: Option<&str>) -> Lang {
    match locale {
        Some(l) if l.trim().to_ascii_lowercase().starts_with("vi") => Lang::Vi,
        _ => Lang::En,
    }
}

/// Ngôn ngữ thật từ lựa chọn của người dùng (và locale hệ thống nếu để tự động).
pub fn resolve(pref: LangPref) -> Lang {
    match pref {
        LangPref::Vi => Lang::Vi,
        LangPref::En => Lang::En,
        LangPref::Auto => lang_from_locale(sys_locale::get_locale().as_deref()),
    }
}

/// Chọn bản theo ngôn ngữ hiện hành. Cả hai đối số đều bắt buộc.
fn pick<T>(vi: T, en: T) -> T {
    match lang() {
        Lang::Vi => vi,
        Lang::En => en,
    }
}

macro_rules! strings {
    ($($name:ident: $vi:expr, $en:expr;)*) => {
        /// Bộ chuỗi tĩnh của một ngôn ngữ.
        pub struct Texts {
            $(pub $name: &'static str,)*
        }

        const VI: Texts = Texts { $($name: $vi,)* };
        const EN: Texts = Texts { $($name: $en,)* };

        #[cfg(test)]
        fn all_fields(t: &Texts) -> Vec<(&'static str, &'static str)> {
            vec![$((stringify!($name), t.$name),)*]
        }
    };
}

/// Bộ chuỗi của ngôn ngữ hiện hành.
pub fn t() -> &'static Texts {
    match lang() {
        Lang::Vi => &VI,
        Lang::En => &EN,
    }
}

impl Texts {
    /// Ba nguyên nhân "vì sao mic không dây nghe nghẹn".
    pub fn why_bullets(&self) -> [&'static str; 3] {
        [self.why_1, self.why_2, self.why_3]
    }

    /// Ba bước cài VB-Cable bằng tay.
    pub fn cable_steps(&self) -> [&'static str; 3] {
        [self.cable_step_1, self.cable_step_2, self.cable_step_3]
    }

    /// Ba bước sau khi Timbre đã mở thư mục chứa bộ cài.
    pub fn cable_ready_steps(&self) -> [&'static str; 3] {
        [
            self.cable_ready_step_1,
            self.cable_ready_step_2,
            self.cable_ready_step_3,
        ]
    }
}

strings! {
    voice_on: "Đổi giọng: BẬT", "Voice changer: ON";
    voice_off: "Đổi giọng: TẮT", "Voice changer: OFF";
    ab_label: "Nghe giọng gốc (A/B)", "Hear original (A/B)";
    meter_in: "Vào", "In";
    meter_out: "Ra", "Out";
    latency_off: "Độ trễ: —", "Latency: —";
    tab_voice: "Giọng", "Voice";
    tab_mic: "Làm rõ mic", "Mic clarity";
    tab_devices: "Thiết bị", "Devices";
    group_basic: "Cơ bản", "Basic";
    group_style: "Phong cách", "Styles";
    group_effect: "Hiệu ứng", "Effects";
    group_user: "Của tôi", "Mine";
    no_user_presets: "Chưa có preset riêng. Chỉnh giọng rồi bấm “Lưu thành preset của tôi”.", "No presets of your own yet. Adjust the voice, then click “Save as my preset”.";
    modified_chip: "Đã chỉnh", "Modified";
    btn_restore: "Khôi phục preset", "Restore preset";
    btn_save_preset: "Lưu thành preset của tôi", "Save as my preset";
    btn_rename: "Đổi tên", "Rename";
    btn_delete: "Xoá", "Delete";
    card_pitch: "Cao độ & formant", "Pitch & formant";
    card_character: "Chất giọng", "Character";
    card_tone: "Âm sắc", "Tone";
    card_space: "Không gian", "Space";
    card_output: "Đầu ra", "Output";
    walkie: "Bộ đàm", "Walkie-talkie";
    walkie_hint: "Băng hẹp, méo nhẹ, có nhiễu", "Narrow band, light distortion, static";
    preset_hint_tune: "Chọn một preset rồi chỉnh thêm; chấm màu là chỗ khác preset gốc.", "Pick a preset, then fine-tune it; a colored dot marks what differs from the preset.";
    dlg_save_title: "Lưu thành preset của tôi", "Save as my preset";
    dlg_save_body: "Đặt tên cho preset. Cài đặt mic (Clear Mic, lọc ồn, gain) không nằm trong preset.", "Name your preset. Mic settings (Clear Mic, noise reduction, gain) are not part of a preset.";
    dlg_save_action: "Lưu preset", "Save preset";
    dlg_rename_title: "Đổi tên preset", "Rename preset";
    dlg_rename_action: "Đổi tên", "Rename";
    dlg_name_placeholder: "Tên preset", "Preset name";
    dlg_delete_title: "Xoá preset", "Delete preset";
    dlg_delete_action: "Xoá preset", "Delete preset";
    dlg_cancel: "Huỷ", "Cancel";
    mic_card_status: "Mic đang dùng", "Mic in use";
    mic_default_name: "Mic mặc định của hệ thống", "System default mic";
    mic_not_found: "Chưa thấy mic nào", "No mic found";
    label_native_rate: "Tần số gốc", "Native rate";
    label_detected_cutoff: "Cắt dò được", "Detected cutoff";
    label_used_cutoff: "Cắt đang dùng", "Cutoff in use";
    detect_needs_engine: "cần bật đổi giọng và nói vài câu", "turn on the voice changer and speak a few sentences";
    cutoff_off: "không dùng", "not used";
    card_clear: "Clear Mic", "Clear Mic";
    clear_switch: "Clear Mic", "Clear Mic";
    clear_switch_hint: "Làm rõ giọng của mic băng hẹp", "Clarifies the voice from narrow-band mics";
    source_label: "Nguồn băng thông", "Bandwidth source";
    source_auto: "Tự động", "Automatic";
    source_narrow: "Băng hẹp 8 kHz", "Narrow 8 kHz";
    source_wide: "Băng hẹp 16 kHz", "Narrow 16 kHz";
    source_full: "Băng rộng", "Full band";
    card_denoise: "Lọc ồn & gain", "Noise reduction & gain";
    denoise_switch: "Lọc ồn", "Noise reduction";
    denoise_hint: "Giảm tiếng quạt, bàn phím, ồn nền", "Reduces fan, keyboard and background noise";
    card_calibrate: "Hiệu chỉnh tự động", "Auto calibration";
    calibrate_btn: "Hiệu chỉnh tự động (đọc 5 giây)", "Auto calibrate (listens for 5 s)";
    calibrate_cancel: "Dừng hiệu chỉnh", "Stop calibrating";
    calibrate_reset: "Bỏ hiệu chỉnh", "Reset calibration";
    calibrate_hint: "Bấm rồi nói liên tục khoảng 5 giây, ví dụ đọc một đoạn văn. Timbre đo phổ giọng của bạn và chỉnh 7 băng EQ cho cân.", "Click, then keep talking for about 5 seconds, for example read a paragraph aloud. Timbre measures your voice spectrum and tunes 7 EQ bands to balance it.";
    calibrate_needs_engine: "Bật “Đổi giọng” ở thanh trên để hiệu chỉnh.", "Turn on “Voice changer” in the top bar to calibrate.";
    calibrate_waiting: "Đang bắt đầu…", "Starting…";
    calibrate_failed: "Chưa nghe đủ tiếng nói, thử lại và nói liên tục.", "Not enough speech heard. Try again and keep talking.";
    calibrate_done: "Đã hiệu chỉnh. Gain từng băng (dB):", "Calibrated. Gain per band (dB):";
    calibrate_reset_done: "Chưa hiệu chỉnh (các băng ở 0 dB).", "Not calibrated (all bands at 0 dB).";
    banner_suggest_action: "Bật Clear Mic", "Turn on Clear Mic";
    why_title: "Vì sao mic không dây nghe nghẹn?", "Why does a wireless mic sound muffled?";
    card_input: "Mic", "Mic";
    card_output_dev: "Đầu ra mic ảo", "Virtual mic output";
    card_monitor: "Nghe lại", "Monitoring";
    card_latency: "Chế độ độ trễ", "Latency mode";
    card_cable: "Mic ảo (VB-Cable)", "Virtual mic (VB-Cable)";
    device_default: "Mặc định của hệ thống", "System default";
    device_missing: "Không thấy thiết bị này", "Device not found";
    device_auto_output: "Tự chọn (cáp ảo nếu có)", "Auto (virtual cable if present)";
    btn_refresh: "Làm mới danh sách", "Refresh list";
    monitor_switch: "Nghe lại giọng đã đổi", "Hear the changed voice";
    monitor_hint: "Phát giọng đã đổi ra thiết bị bên dưới để tự nghe", "Plays the changed voice on the device below so you can hear yourself";
    monitor_warn: "Dùng tai nghe để tránh hú: nếu phát ra loa, mic sẽ thu lại tiếng loa.", "Use headphones to avoid feedback: through speakers, the mic will pick the sound up again.";
    latency_low: "Thấp (~50 ms)", "Low (~50 ms)";
    latency_low_hint: "Phản hồi nhanh nhất; hạ giọng nam có thể lệch cao độ", "Fastest response; lowering a male voice may drift in pitch";
    latency_balanced: "Cân bằng (~80 ms)", "Balanced (~80 ms)";
    latency_balanced_hint: "Khuyên dùng", "Recommended";
    latency_quality: "Chất lượng (~140 ms)", "Quality (~140 ms)";
    latency_quality_hint: "Giọng mượt nhất, trễ rõ hơn", "Smoothest voice, more noticeable delay";
    cable_found_prefix: "Đã thấy ", "Found ";
    cable_found_howto: "Trong Discord/Zalo/game chọn micro: CABLE Output (VB-Audio Virtual Cable)", "In Discord/Zalo/games pick the microphone: CABLE Output (VB-Audio Virtual Cable)";
    cable_missing: "Chưa thấy mic ảo. Timbre cần VB-Audio Virtual Cable (miễn phí) để đưa giọng vào Discord, Zalo, game:", "No virtual mic found. Timbre needs VB-Audio Virtual Cable (free) to send your voice into Discord, Zalo and games:";
    cable_open_btn: "Mở trang tải VB-Cable", "Open the VB-Cable download page";
    cable_mac_note: "Trên macOS, BlackHole đóng vai trò tương tự VB-Cable.", "On macOS, BlackHole plays the same role as VB-Cable.";
    blackhole_btn: "Mở trang BlackHole", "Open the BlackHole page";
    cable_missing_short: "Chưa thấy mic ảo. Timbre cần VB-Audio Virtual Cable (miễn phí) để đưa giọng vào Discord, Zalo, game.", "No virtual mic found. Timbre needs VB-Audio Virtual Cable (free) to send your voice into Discord, Zalo and games.";
    cable_install_hint: "Timbre tải gói chính thức của VB-Audio, kiểm tra, giải nén rồi mở thư mục chứa bộ cài. Bạn tự chạy bộ cài bằng quyền quản trị.", "Timbre downloads the official VB-Audio package, verifies it, extracts it and opens the folder with the installer. You run the installer as administrator yourself.";
    cable_install_btn: "Cài mic ảo (VB-Cable)", "Install virtual mic (VB-Cable)";
    cable_retry_btn: "Thử lại", "Try again";
    cable_cancel_btn: "Huỷ", "Cancel";
    cable_ready: "Đã mở thư mục, file VBCABLE_Setup_x64.exe được chọn sẵn. Làm tiếp 3 bước:", "The folder is open with VBCABLE_Setup_x64.exe selected. Then follow these 3 steps:";
    cable_ready_step_1: "1. Chuột phải vào file đó, chọn Run as administrator.", "1. Right-click that file and choose Run as administrator.";
    cable_ready_step_2: "2. Trong cửa sổ VB-Audio bấm Install Driver.", "2. In the VB-Audio window click Install Driver.";
    cable_ready_step_3: "3. Khởi động lại máy, mở lại Timbre rồi bấm “Làm mới danh sách”.", "3. Restart your PC, reopen Timbre and click “Refresh list”.";
    cable_fail_network: "Không tải được bộ cài (lỗi mạng). Kiểm tra kết nối rồi bấm Thử lại.", "Couldn't download the installer (network error). Check your connection and click Try again.";
    cable_fail_hash: "File tải về không khớp bản đã kiểm tra nên Timbre không chạy nó. Bấm Thử lại, hoặc tải từ trang của VB-Audio.", "The downloaded file doesn't match the verified version, so Timbre won't run it. Click Try again, or download it from the VB-Audio site.";
    cable_fail_other: "Không chuẩn bị được bộ cài. Bấm Thử lại, hoặc tải từ trang của VB-Audio.", "Couldn't prepare the installer. Click Try again, or download it from the VB-Audio site.";
    cable_credit: "VB-CABLE là phần mềm donationware của VB-Audio (vb-cable.com). Thấy hữu ích thì ủng hộ tác giả.", "VB-CABLE is donationware by VB-Audio (vb-cable.com). If it's useful to you, consider supporting the author.";
    banner_no_cable: "Chưa có mic ảo nên Discord/Zalo chưa nhận được giọng đã đổi.", "No virtual mic yet, so Discord/Zalo can't receive the changed voice.";
    banner_no_cable_action: "Cài ngay", "Install now";
    settings_save_failed: "Không lưu được cài đặt. Kiểm tra quyền ghi thư mục cấu hình.", "Couldn't save settings. Check write permission on the config folder.";
    engine_busy: "Không bật được đổi giọng. Thử lại sau vài giây.", "Couldn't turn on the voice changer. Try again in a few seconds.";
    voice_starting: "Đang khởi động…", "Starting…";
    chip_waiting: "Đang chờ thiết bị…", "Waiting for device…";
    dlg_tray_title: "Timbre vẫn chạy ở khay hệ thống", "Timbre keeps running in the system tray";
    dlg_tray_body: "Đóng cửa sổ chỉ ẩn Timbre xuống khay hệ thống để đổi giọng không bị ngắt. Bấm icon ở khay để mở lại; muốn thoát hẳn thì chọn “Thoát” trong menu khay, hoặc bật “Đóng cửa sổ là thoát hẳn” ở tab Cài đặt.", "Closing the window only hides Timbre in the system tray so the voice changer isn't interrupted. Click the tray icon to reopen it; to quit completely choose “Quit” in the tray menu, or turn on “Closing the window quits” in Settings.";
    dlg_tray_stay: "Ở lại", "Stay";
    dlg_tray_action: "Ẩn xuống khay", "Hide to tray";
    fav_full: "Đã đủ 9 preset yêu thích. Bỏ bớt một preset rồi thêm lại.", "You already have 9 favorite presets. Remove one, then add this again.";
    tab_settings: "Cài đặt", "Settings";
    card_background: "Chạy nền", "Background";
    autostart: "Khởi động cùng Windows", "Start with Windows";
    autostart_hint: "Mở thẳng xuống khay khi đăng nhập, không hiện cửa sổ.", "Opens straight to the tray when you sign in, without showing the window.";
    autostart_failed: "Không đổi được khởi động cùng Windows. Kiểm tra quyền ghi thư mục Startup của bạn.", "Couldn't change start with Windows. Check write permission on your Startup folder.";
    auto_voice: "Tự bật đổi giọng khi khởi động", "Turn on the voice changer at startup";
    auto_voice_hint: "Nhớ trạng thái BẬT của lần trước và bật lại khi mở Timbre.", "Remembers that it was ON last time and turns it on when Timbre opens.";
    close_to_exit: "Đóng cửa sổ là thoát hẳn", "Closing the window quits";
    close_to_exit_hint: "Tắt: nút X chỉ ẩn Timbre xuống khay hệ thống.", "Off: the X button only hides Timbre in the system tray.";
    card_hotkeys: "Phím tắt", "Hotkeys";
    hotkey_hint: "Phím tắt chạy cả khi đang chơi game. Game mở bằng quyền quản trị có thể chặn chúng. Esc để huỷ khi đang ghi.", "Hotkeys work while you're in a game. Games running as administrator may block them. Press Esc to cancel while recording.";
    hotkey_toggle_voice: "Bật/tắt đổi giọng", "Toggle voice changer";
    hotkey_toggle_bypass: "Nghe giọng gốc (A/B)", "Hear original (A/B)";
    hotkey_favorites: "Preset yêu thích 1–9", "Favorite presets 1–9";
    hotkey_unset: "Chưa gán", "Not set";
    hotkey_capturing: "Bấm tổ hợp phím…", "Press a combination…";
    hotkey_needs_mod: "Cần giữ Ctrl, Alt hoặc Win cùng một phím khác.", "Hold Ctrl, Alt or Win together with another key.";
    hotkey_needs_digit: "Giữ phím bổ trợ rồi bấm một số từ 1 đến 9.", "Hold the modifier keys, then press a number from 1 to 9.";
    hotkey_in_use: "Tổ hợp này đang bị chương trình khác dùng. Chọn tổ hợp khác.", "This combination is used by another program. Pick a different one.";
    hotkey_unsupported: "Hệ điều hành này chưa hỗ trợ phím tắt toàn cục.", "This operating system doesn't support global hotkeys yet.";
    why_1: "Mic bị nén băng hẹp. Bluetooth ở chế độ gọi (HFP) chỉ truyền mic 8 hoặc 16 kHz, và nhiều tai nghe 2.4 GHz cũng chỉ truyền mic 16 kHz: mất dải trên 4–8 kHz nên phụ âm s, x, ch bị mờ. Tai nghe như Corsair HS80 không bị vì mic 96 kHz qua Slipstream. Cách kiểm: Windows Sound > Recording > Properties > Advanced > Default Format.", "The mic is squeezed into a narrow band. Bluetooth in call mode (HFP) only carries the mic at 8 or 16 kHz, and many 2.4 GHz headsets also send the mic at just 16 kHz: everything above 4–8 kHz is lost, so s, sh and ch blur. Headsets like the Corsair HS80 are fine because their mic runs at 96 kHz over Slipstream. How to check: Windows Sound > Recording > Properties > Advanced > Default Format.";
    why_2: "Nhiều lớp lọc ồn chồng nhau: phần mềm của hãng tai nghe, Krisp/khử vọng của Discord và Audio enhancements của Windows làm giọng như nói dưới nước. Hãy tắt bớt và chỉ dùng bộ lọc ồn “Tốt” của Timbre.", "Several noise filters stacked on top of each other: the headset maker's software, Discord's Krisp/echo cancellation and Windows Audio enhancements make you sound underwater. Turn the extras off and use only Timbre's “Good” noise filter.";
    why_3: "Vị trí mic: đặt ngang khoé miệng, cách khoảng 2–3 đốt ngón tay.", "Mic position: level with the corner of your mouth, about 2–3 finger widths away.";
    cable_step_1: "1. Tải VB-Cable từ trang chủ, giải nén và chạy VBCABLE_Setup_x64.exe bằng quyền quản trị.", "1. Download VB-Cable from its home page, extract it and run VBCABLE_Setup_x64.exe as administrator.";
    cable_step_2: "2. Khởi động lại máy, rồi bấm “Làm mới danh sách” ở đây.", "2. Restart your PC, then click “Refresh list” here.";
    cable_step_3: "3. Trong Discord/Zalo/game chọn micro là CABLE Output; đầu ra của Timbre là CABLE Input.", "3. In Discord/Zalo/games choose CABLE Output as the microphone; Timbre's output is CABLE Input.";
    card_appearance: "Giao diện", "Appearance";
    theme_label: "Màu giao diện", "Color mode";
    follow_system: "Theo hệ thống", "Follow system";
    theme_light: "Sáng", "Light";
    theme_dark: "Tối", "Dark";
    language_label: "Ngôn ngữ", "Language";
    lang_vi: "Tiếng Việt", "Tiếng Việt";
    lang_en: "English", "English";
    btn_export: "Xuất…", "Export…";
    btn_import: "Nhập preset…", "Import presets…";
    card_updates: "Cập nhật", "Updates";
    auto_update: "Tự kiểm tra bản mới", "Check for updates automatically";
    auto_update_hint: "Mỗi ngày hỏi GitHub một lần xem có bản mới không. Timbre chỉ tải và cài khi bạn bấm “Cập nhật”.", "Asks GitHub about once a day whether a newer version exists. Timbre only downloads and installs when you click “Update”.";
    btn_update_now: "Cập nhật", "Update";
    btn_update_retry: "Thử lại", "Try again";
    btn_update_open_page: "Mở trang tải", "Open download page";
    update_portable: "Bạn đang dùng bản portable nên Timbre không chạy bộ cài. Đã mở trang tải: lấy file portable.zip mới, thoát Timbre rồi giải nén đè lên bản cũ.", "You are running the portable version, so Timbre won\'t run the installer. The download page is open: get the new portable.zip, quit Timbre and extract it over the old copy.";
    update_installing: "Đang cài bản mới. Timbre sẽ tự đóng và mở lại sau vài giây.", "Installing the update. Timbre will close and reopen by itself in a few seconds.";
    update_fail_network: "Không tải được bản cập nhật. Kiểm tra kết nối mạng rồi thử lại, hoặc mở trang tải để tải thủ công.", "Couldn't download the update. Check your network connection and try again, or open the download page to get it manually.";
    update_fail_hash: "Bản tải về không khớp mã kiểm tra của bản phát hành nên Timbre không chạy nó. Thử lại, hoặc tải thủ công từ trang tải.", "The downloaded file doesn't match the release's checksum, so Timbre won't run it. Try again, or download it manually from the download page.";
    update_fail_other: "Không chạy được bộ cài. Mở trang tải để cài thủ công.", "Couldn't start the installer. Open the download page to install it manually.";
    route_title: "Giọng của bạn đang đi", "Where your voice is going";
    route_virtual_mic: "Bạn đang chọn mic ảo làm mic vào. Nó chỉ chứa giọng đã đổi của chính Timbre nên sẽ không nghe thấy gì. Chọn mic thật ở tab Thiết bị.", "A virtual mic is selected as the input. It only carries Timbre's own changed voice, so there is nothing to hear. Pick your real mic on the Devices tab.";
    route_no_signal: "Mic không có tín hiệu. Kiểm tra mic có đang tắt tiếng không, hoặc chọn mic khác ở tab Thiết bị.", "No signal from the mic. Check that it isn't muted, or pick another mic on the Devices tab.";
    route_to_speakers: "Giọng đã đổi đang phát ra loa/tai nghe, Discord/Zalo/game chưa nhận được. Chọn đầu ra CABLE Input ở tab Thiết bị (hoặc cài mic ảo).", "The changed voice is playing out of your speakers/headphones, so Discord/Zalo/games can't receive it. Pick CABLE Input as the output on the Devices tab (or install the virtual mic).";
    route_bypass: "Đang bật “Nghe giọng gốc (A/B)” (Ctrl+Alt+B) nên mọi người nghe giọng gốc. Tắt nó để họ nghe giọng đã đổi.", "“Hear original (A/B)” (Ctrl+Alt+B) is on, so everyone hears your original voice. Turn it off to let them hear the changed one.";
    route_natural: "Đang chọn “Giọng gốc” nên giọng gần như không đổi. Chọn một preset như “Nam trầm” ở danh sách bên trái.", "“Original voice” is selected, so your voice is barely changed. Pick a preset such as “Deep male” from the list on the left.";
    route_ok: "Trong Discord/Zalo/game chọn micro: CABLE Output. Nếu để nguyên mic tai nghe thì mọi người vẫn nghe giọng gốc.", "In Discord/Zalo/games choose the microphone “CABLE Output”. If you leave your headset mic selected, everyone still hears your original voice.";
    err_no_real_input: "Máy chỉ có mic ảo (như CABLE Output), chưa có mic thật nào. Cắm mic hoặc tai nghe có mic rồi bấm “Làm mới danh sách” ở tab Thiết bị.", "Only virtual mics (like CABLE Output) were found, and no real microphone. Plug in a mic or a headset, then click “Refresh list” on the Devices tab.";
    err_no_real_output: "Máy chỉ có đầu ra ảo (như CABLE Input), chưa có loa hay tai nghe thật để nghe lại. Cắm tai nghe rồi bấm “Làm mới danh sách” ở tab Thiết bị.", "Only virtual outputs (like CABLE Input) were found, and no real speakers or headphones to listen on. Plug in headphones, then click “Refresh list” on the Devices tab.";
    btn_check_now: "Kiểm tra ngay", "Check now";
    update_checking: "Đang kiểm tra…", "Checking…";
    update_failed: "Không kiểm tra được bản mới. Kiểm tra kết nối mạng rồi thử lại.", "Couldn't check for updates. Check your network connection and try again.";
    btn_view_update: "Xem bản mới", "View release";
    btn_skip_update: "Bỏ qua bản này", "Skip this version";
    tab_soundboard: "Soundboard", "Soundboard";
    denoise_engine_label: "Bộ lọc ồn", "Noise filter";
    denoise_light: "Nhẹ (RNNoise, +20 ms)", "Light (RNNoise, +20 ms)";
    denoise_strong: "Tốt (AI DeepFilterNet, +45 ms)", "Good (AI DeepFilterNet, +45 ms)";
    denoise_engine_hint: "Đổi bộ lọc sẽ dựng lại đổi giọng trong giây lát; Tốt cần máy khỏe hơn.", "Switching rebuilds the voice chain for a moment; Good needs a stronger PC.";
    denoise_overload: "Máy hơi yếu cho bộ lọc Tốt, nên dùng Nhẹ", "This PC struggles with the Good filter, use Light";
    rec_title: "Nghe thử giọng đã đổi", "Hear your changed voice";
    rec_btn: "Thu thử 5 giây", "Test record 5 s";
    rec_needs_engine: "Bật Đổi giọng ở trên rồi mới thu thử được.", "Turn the voice changer on above to record a test.";
    err_log_hint: " Nhật ký: %LOCALAPPDATA%\\Timbre\\timbre.log", " Log: %LOCALAPPDATA%\\Timbre\\timbre.log";
    rec_recording: "Đang thu… hãy nói vài câu", "Recording… say a few sentences";
    rec_hear_original: "Nghe gốc", "Hear original";
    rec_processing: "Đang xử lý…", "Processing…";
    rec_stop: "Dừng nghe", "Stop";
    rec_again: "Thu lại", "Record again";
    rec_done_hint: "Phát ra tai nghe/loa của bạn, không đi vào mic ảo.", "Plays to your headphones/speakers, never into the virtual mic.";
    sb_intro: "Clip chạy sau bộ đổi giọng nên không bị đổi giọng; vào cả mic ảo. Chỉ phát khi Đổi giọng đang BẬT.", "Clips play after the voice changer, so they are not altered, and go into the virtual mic. They only play while the voice changer is ON.";
    sb_add: "Thêm clip…", "Add clips…";
    sb_stop_all: "Dừng tất cả", "Stop all";
    sb_stop_all_hotkey: "Phím tắt dừng tất cả", "Stop-all hotkey";
    sb_to_headphones: "Phát cả vào tai nghe của tôi", "Also play to my headphones";
    sb_to_headphones_hint: "Khi “Nghe lại giọng đã đổi” ở tab Thiết bị đã bật thì bạn nghe clip sẵn rồi.", "If “Hear the changed voice” on the Devices tab is on, you already hear the clips.";
    sb_empty: "Chưa có clip. Bấm “Thêm clip…” (wav, mp3, ogg, flac; tối đa 30 giây mỗi clip, 32 clip).", "No clips yet. Click “Add clips…” (wav, mp3, ogg, flac; up to 30 s each, 32 clips).";
    sb_play: "Phát", "Play";
    sb_stop: "Dừng", "Stop";
    sb_play_tip: "Bật Đổi giọng để phát clip vào mic ảo.", "Turn the voice changer on to play clips into the virtual mic.";
    sb_volume: "Âm lượng", "Volume";
    sb_hotkey: "Phím tắt", "Hotkey";
    sb_loading: "Đang giải mã…", "Decoding…";
    sb_remove: "Gỡ", "Remove";
    sb_rename: "Đổi tên", "Rename";
    sb_rename_title: "Đổi tên clip", "Rename clip";
    sb_err_not_found: "Không tìm thấy file", "File not found";
    sb_err_unreadable: "Không đọc được file", "Can't read the file";
    sb_err_unsupported: "Định dạng không hỗ trợ hoặc file hỏng", "Unsupported format or damaged file";
    sb_err_empty: "File không có âm thanh", "The file has no audio";
    sb_err_too_long: "Clip dài quá 30 giây", "Clip is longer than 30 s";
    sb_full: "Đã đủ 32 clip. Gỡ bớt rồi thêm tiếp.", "You already have 32 clips. Remove some to add more.";
}

pub fn latency_chip(ms: f32) -> String {
    match lang() {
        Lang::Vi => format!("Độ trễ ~{ms:.0} ms"),
        Lang::En => format!("Latency ~{ms:.0} ms"),
    }
}

/// "Còn 3 s" khi đang thu thử.
pub fn rec_countdown(left_secs: u32) -> String {
    match lang() {
        Lang::Vi => format!("Còn {left_secs} giây"),
        Lang::En => format!("{left_secs} s left"),
    }
}

/// Vì sao giọng ra mic ảo giống hệt giọng gốc (cho dòng trạng thái của thẻ "Giọng của bạn đang đi").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SameReason {
    /// Đang bật "Nghe giọng gốc" (A/B).
    Bypass,
    /// Preset "Giọng gốc" chưa chỉnh gì.
    NaturalPreset,
}

/// Nút nghe bản đã đổi, kèm tên preset đang nghe thử.
pub fn rec_hear_changed_as(preset: &str) -> String {
    match lang() {
        Lang::Vi => format!("Nghe đã đổi: {preset}"),
        Lang::En => format!("Hear changed: {preset}"),
    }
}

/// Lúc đang chọn "Giọng gốc": bản đã đổi gần như giống bản gốc, không cần thu lại để thử preset khác.
pub fn rec_natural_hint() -> &'static str {
    pick(
        "Đang chọn “Giọng gốc” nên bản đã đổi gần như giống bản gốc. Chọn preset khác, ví dụ “Nam trầm”, rồi nghe lại, không cần thu lại.",
        "“Original voice” is selected, so the changed take sounds almost the same as the original. Pick another preset, such as “Deep male”, then listen again, no need to record again.",
    )
}

pub fn rec_play_failed(e: &EngineError) -> String {
    match lang() {
        Lang::Vi => format!("Không phát được ra tai nghe/loa: {}", engine_error(e)),
        Lang::En => format!(
            "Couldn't play to your headphones/speakers: {}",
            engine_error(e)
        ),
    }
}

pub fn sb_error(e: DecodeError) -> &'static str {
    let t = t();
    match e {
        DecodeError::NotFound => t.sb_err_not_found,
        DecodeError::Unreadable => t.sb_err_unreadable,
        DecodeError::Unsupported => t.sb_err_unsupported,
        DecodeError::Empty => t.sb_err_empty,
        DecodeError::TooLong => t.sb_err_too_long,
    }
}

/// Báo riêng từng file thêm lỗi.
pub fn sb_add_failed(file: &str, e: DecodeError) -> String {
    match lang() {
        Lang::Vi => format!("Không thêm được “{file}”: {}.", sb_error(e)),
        Lang::En => format!("Couldn't add “{file}”: {}.", sb_error(e)),
    }
}

pub fn sb_bad_extension(file: &str) -> String {
    match lang() {
        Lang::Vi => format!("“{file}” không phải wav, mp3, ogg hay flac."),
        Lang::En => format!("“{file}” is not a wav, mp3, ogg or flac file."),
    }
}

pub fn sb_seconds(secs: f32) -> String {
    format!("{secs:.1} s")
}

pub fn xrun_chip(n: u64) -> String {
    format!("Xrun {n}")
}

pub fn knob_label(k: crate::knobs::Knob) -> &'static str {
    use crate::knobs::Knob::*;
    match k {
        Pitch => pick("Cao độ", "Pitch"),
        Formant => pick("Formant", "Formant"),
        Jitter => pick("Run giọng", "Voice tremor"),
        TremoloRate => pick("Rung tần số", "Tremolo rate"),
        TremoloDepth => pick("Độ sâu rung", "Tremolo depth"),
        Breath => pick("Hơi thở", "Breathiness"),
        RobotMix => pick("Robot", "Robot"),
        RobotFreq => pick("Tần số robot", "Robot frequency"),
        Drive => pick("Méo", "Distortion"),
        EqLow => pick("Trầm", "Bass"),
        EqMid => pick("Trung", "Mid"),
        EqMidHz => pick("Tần số trung", "Mid frequency"),
        EqHigh => pick("Bổng", "Treble"),
        ReverbMix => pick("Vang", "Reverb"),
        ReverbSize => pick("Kích thước phòng", "Room size"),
        Compress => pick("Nén", "Compression"),
        OutputGain => pick("Âm lượng ra", "Output volume"),
        InputGain => pick("Gain mic", "Mic gain"),
        DenoiseMix => pick("Mức lọc ồn", "Noise reduction level"),
        ClearAmount => pick("Mức phục hồi", "Restore level"),
        NasalCut => pick("Cắt âm mũi", "Nasal cut"),
        MudCut => pick("Cắt âm đục", "Mud cut"),
        Presence => pick("Độ rõ (presence)", "Presence"),
        Air => pick("Độ thoáng (air)", "Air"),
    }
}

/// Đơn vị của núm cao độ.
pub fn unit_semitone() -> &'static str {
    pick("bán cung", "semitones")
}

pub fn dlg_delete_body(name: &str) -> String {
    match lang() {
        Lang::Vi => format!("Xoá “{name}”? Việc này không hoàn tác được."),
        Lang::En => format!("Delete “{name}”? This can't be undone."),
    }
}

pub fn untitled_preset_error() -> &'static str {
    pick("Hãy đặt tên cho preset.", "Give the preset a name.")
}

pub fn preset_io_error(e: &std::io::Error) -> String {
    match lang() {
        Lang::Vi => format!("Không ghi được preset: {e}. Kiểm tra quyền ghi thư mục cấu hình."),
        Lang::En => {
            format!("Couldn't write the preset: {e}. Check write permission on the config folder.")
        }
    }
}

/// Nhãn băng hẹp trên thẻ mic; `bluetooth` chỉ khi tên thiết bị thật sự là Hands-Free.
pub fn narrowband_card_line(khz: f32, bluetooth: bool) -> String {
    let tag = if bluetooth { " (Bluetooth)" } else { "" };
    match lang() {
        Lang::Vi => format!("Mic băng hẹp{tag} — băng thông ~{khz:.0} kHz"),
        Lang::En => format!("Narrowband mic{tag} — ~{khz:.0} kHz bandwidth"),
    }
}

pub fn banner_narrowband(khz: f32) -> String {
    match lang() {
        Lang::Vi => {
            format!("Mic này chỉ truyền tới ~{khz:.0} kHz nên nghe nghẹn. Bật Clear Mic để rõ hơn.")
        }
        Lang::En => format!(
            "This mic only carries up to ~{khz:.0} kHz, so it sounds muffled. Turn on Clear Mic for a clearer voice."
        ),
    }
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

pub fn default_device_hint(rate: &str) -> String {
    match lang() {
        Lang::Vi => format!("mặc định · {rate}"),
        Lang::En => format!("default · {rate}"),
    }
}

pub fn cable_downloading(done: u64, total: u64) -> String {
    let pct = cable_percent(done, total);
    match lang() {
        Lang::Vi => format!("Đang tải bộ cài chính thức của VB-Audio… {pct}%"),
        Lang::En => format!("Downloading the official VB-Audio installer… {pct}%"),
    }
}

/// Phần trăm đã tải, kẹp 0..=100.
pub fn cable_percent(done: u64, total: u64) -> u32 {
    if total == 0 {
        return 0;
    }
    (done.min(total) * 100 / total) as u32
}

fn dev_kind(kind: &str) -> &'static str {
    match (kind, lang()) {
        ("input", _) => "mic",
        ("playback", Lang::Vi) => "thiết bị nghe",
        ("playback", Lang::En) => "listening device",
        (_, Lang::Vi) => "đầu ra",
        (_, Lang::En) => "output",
    }
}

/// Viết hoa chữ đầu (để đứng đầu câu).
fn capitalize(s: &str) -> String {
    let mut it = s.chars();
    it.next()
        .map(|c| c.to_uppercase().chain(it).collect())
        .unwrap_or_default()
}

/// Lời báo gốc của backend cho người dùng gửi lại, cắt ở 160 ký tự.
fn error_detail(reason: &str) -> String {
    let short: String = reason.chars().take(160).collect();
    match lang() {
        Lang::Vi => format!(" Chi tiết: {short}"),
        Lang::En => format!(" Details: {short}"),
    }
}

/// Lỗi mở thiết bị theo nguyên nhân đoán được, kèm chi tiết + đường dẫn nhật ký.
fn device_open_error(e: &EngineError, kind: &str, name: &str) -> String {
    let lang = lang();
    let main = match (e.cause(), lang) {
        (DeviceCause::InUse, Lang::Vi) => format!(
            "“{name}” đang bị một ứng dụng khác giữ độc quyền. Đóng ứng dụng đó, hoặc tắt độc quyền: Cài đặt âm thanh > thiết bị > Thuộc tính > Nâng cao > bỏ chọn “Cho phép ứng dụng nắm quyền điều khiển độc quyền”."
        ),
        (DeviceCause::InUse, Lang::En) => format!(
            "Another app has exclusive control of “{name}”. Close it, or turn off exclusive mode: Sound settings > device > Properties > Advanced > untick “Allow applications to take exclusive control of this device”."
        ),
        (DeviceCause::AccessDenied, Lang::Vi) if kind == "input" => "Windows đang chặn quyền dùng micro. Vào Cài đặt > Quyền riêng tư và bảo mật > Micro, bật “Truy cập micro” VÀ “Cho phép ứng dụng máy tính truy cập micro” (Timbre là ứng dụng máy tính nên không có tên riêng trong danh sách ứng dụng Store).".to_owned(),
        (DeviceCause::AccessDenied, Lang::En) if kind == "input" => "Windows is blocking microphone access. Go to Settings > Privacy & security > Microphone and turn on “Microphone access” AND “Let desktop apps access your microphone” (Timbre is a desktop app, so it isn't listed among Store apps).".to_owned(),
        (DeviceCause::AccessDenied, Lang::Vi) => {
            format!("Windows từ chối mở {} “{name}”.", dev_kind(kind))
        }
        (DeviceCause::AccessDenied, Lang::En) => {
            format!("Windows denied access to the {} “{name}”.", dev_kind(kind))
        }
        (DeviceCause::Gone, Lang::Vi) => format!(
            "{} “{name}” vừa bị ngắt hoặc kết nối lại (tai nghe không dây hay bị vậy). Đợi vài giây rồi bật lại.",
            capitalize(dev_kind(kind))
        ),
        (DeviceCause::Gone, Lang::En) => format!(
            "The {} “{name}” was just disconnected or reconnected (wireless headsets often do this). Wait a few seconds and turn it on again.",
            dev_kind(kind)
        ),
        (DeviceCause::Other, Lang::Vi) => {
            format!("Không mở được {} “{name}”.", dev_kind(kind))
        }
        (DeviceCause::Other, Lang::En) => {
            format!("Couldn't open the {} “{name}”.", dev_kind(kind))
        }
    };
    let detail = e.reason().map(error_detail).unwrap_or_default();
    format!("{main}{detail}{}", t().err_log_hint)
}

/// Lỗi khởi động engine, đổi sang lời dễ hiểu (chi tiết kỹ thuật chỉ vào log).
pub fn engine_error(e: &EngineError) -> String {
    let lang = lang();
    match e {
        EngineError::NoDefaultDevice(kind) => match lang {
            Lang::Vi => format!(
                "Hệ thống chưa có {} mặc định. Cắm thiết bị rồi bấm “Làm mới danh sách” ở tab Thiết bị.",
                dev_kind(kind)
            ),
            Lang::En => format!(
                "The system has no default {}. Plug a device in, then click “Refresh list” on the Devices tab.",
                dev_kind(kind)
            ),
        },
        EngineError::NoRealInput => t().err_no_real_input.to_owned(),
        EngineError::NoRealOutput => t().err_no_real_output.to_owned(),
        EngineError::DeviceNotFound { kind, name } => match lang {
            Lang::Vi => format!(
                "Không thấy {} “{name}”, có thể đã bị rút ra. Chọn lại ở tab Thiết bị.",
                dev_kind(kind)
            ),
            Lang::En => format!(
                "Couldn't find {} “{name}”; it may have been unplugged. Pick another on the Devices tab.",
                dev_kind(kind)
            ),
        },
        EngineError::DeviceConfig { kind, name, .. }
        | EngineError::UnsupportedFormat { kind, name, .. }
        | EngineError::BuildStream { kind, name, .. }
        | EngineError::PlayStream { kind, name, .. } => device_open_error(e, kind, name),
        EngineError::Resampler(_) | EngineError::HostThread(_) => t().engine_busy.to_owned(),
    }
}

pub fn tray_labels() -> timbre_platform::tray::TrayLabels {
    let (voice_toggle, favorites, no_favorites, open, quit) = match lang() {
        Lang::Vi => (
            "Đổi giọng: Bật/Tắt",
            "Preset yêu thích",
            "Chưa có preset yêu thích",
            "Mở Timbre",
            "Thoát",
        ),
        Lang::En => (
            "Voice changer: On/Off",
            "Favorite presets",
            "No favorite presets yet",
            "Open Timbre",
            "Quit",
        ),
    };
    timbre_platform::tray::TrayLabels {
        tooltip: APP_NAME.to_owned(),
        voice_toggle: voice_toggle.to_owned(),
        favorites: favorites.to_owned(),
        no_favorites: no_favorites.to_owned(),
        open: open.to_owned(),
        quit: quit.to_owned(),
    }
}

pub fn hotkey_favorites_value(mods: &str) -> String {
    format!("{mods}+1…9")
}

// ---- tên preset -----------------------------------------------------------------------------

/// Tên tiếng Anh của preset dựng sẵn theo id (dsp chỉ có tên tiếng Việt).
fn builtin_name_en(id: &str) -> Option<&'static str> {
    Some(match id {
        "natural" => "Original voice",
        "male_deep" => "Deep male",
        "male_young" => "Young male",
        "female" => "Female",
        "female_low" => "Low female",
        "girl" => "Girl",
        "boy" => "Boy",
        "old_man" => "Old man",
        "old_woman" => "Old woman",
        "high" => "High-pitched",
        "low" => "Low and hollow",
        "night_storyteller" => "Late-night storyteller",
        "radio_host" => "Radio host",
        "commentator" => "Commentator",
        "robot" => "Robot",
        "monster" => "Monster",
        "chipmunk" => "Chipmunk",
        "walkie" => "Walkie-talkie",
        "cave" => "In a cave",
        _ => return None,
    })
}

/// Tên hiển thị của preset: dựng sẵn dịch theo id, của người dùng giữ nguyên.
pub fn preset_name(p: &Preset) -> String {
    if p.group == PresetGroup::User {
        return p.name.clone();
    }
    match lang() {
        Lang::Vi => p.name.clone(),
        Lang::En => builtin_name_en(&p.id).map_or_else(|| p.name.clone(), str::to_owned),
    }
}

// ---- xuất/nhập preset, cập nhật ---------------------------------------------------------------

pub fn export_done(name: &str) -> String {
    match lang() {
        Lang::Vi => format!("Đã xuất “{name}”."),
        Lang::En => format!("Exported “{name}”."),
    }
}

pub fn export_failed(e: &std::io::Error) -> String {
    match lang() {
        Lang::Vi => format!("Không xuất được preset: {e}. Chọn thư mục khác rồi thử lại."),
        Lang::En => format!("Couldn't export the preset: {e}. Pick another folder and try again."),
    }
}

pub fn import_done(n: usize) -> String {
    match (lang(), n) {
        (Lang::Vi, _) => format!("Đã nhập {n} preset."),
        (Lang::En, 1) => "Imported 1 preset.".to_owned(),
        (Lang::En, _) => format!("Imported {n} presets."),
    }
}

pub fn import_failed(file: &str, why: &crate::transfer::ImportError) -> String {
    use crate::transfer::ImportError::*;
    let reason = match (why, lang()) {
        (TooLarge, Lang::Vi) => "file quá lớn (tối đa 64 KB)".to_owned(),
        (TooLarge, Lang::En) => "file is too large (64 KB max)".to_owned(),
        (Unreadable(e), Lang::Vi) => format!("không đọc được file ({e})"),
        (Unreadable(e), Lang::En) => format!("couldn't read the file ({e})"),
        (NotPreset, Lang::Vi) => "không phải file preset của Timbre".to_owned(),
        (NotPreset, Lang::En) => "not a Timbre preset file".to_owned(),
        (Unsupported(v), Lang::Vi) => format!("phiên bản file {v} mới hơn bản Timbre này hỗ trợ"),
        (Unsupported(v), Lang::En) => {
            format!("file version {v} is newer than this Timbre supports")
        }
        (Empty, Lang::Vi) => "preset không có tên".to_owned(),
        (Empty, Lang::En) => "the preset has no name".to_owned(),
        (NotSaved(e), Lang::Vi) => format!("không lưu được vào kho preset ({e})"),
        (NotSaved(e), Lang::En) => format!("couldn't save it to the preset folder ({e})"),
    };
    match lang() {
        Lang::Vi => format!("Không nhập được “{file}”: {reason}."),
        Lang::En => format!("Couldn't import “{file}”: {reason}."),
    }
}

pub fn file_dialog_failed() -> &'static str {
    pick(
        "Không mở được hộp thoại chọn file.",
        "Couldn't open the file dialog.",
    )
}

pub fn version_line(ver: &str) -> String {
    match lang() {
        Lang::Vi => format!("Phiên bản {ver}"),
        Lang::En => format!("Version {ver}"),
    }
}

pub fn update_banner(ver: &str) -> String {
    match lang() {
        Lang::Vi => format!("Có Timbre {ver}"),
        Lang::En => format!("Timbre {ver} is available"),
    }
}

/// "Đang tải Timbre 0.3.0… 42%".
pub fn update_downloading(ver: &str, done: u64, total: u64) -> String {
    let pct = cable_percent(done, total);
    match lang() {
        Lang::Vi => format!("Đang tải Timbre {ver}… {pct}%"),
        Lang::En => format!("Downloading Timbre {ver}… {pct}%"),
    }
}

/// Dòng đường đi của giọng: mic → preset → đầu ra.
pub fn route_line(mic: &str, preset: &str, output: &str) -> String {
    format!("{mic}  →  {preset}  →  {output}")
}

/// Câu của dòng trạng thái ở thẻ "Giọng của bạn đang đi".
pub fn route_status(s: RouteStatus) -> &'static str {
    let t = t();
    match s {
        RouteStatus::MicIsVirtual => t.route_virtual_mic,
        RouteStatus::NoSignal => t.route_no_signal,
        RouteStatus::OutputNotVirtual => t.route_to_speakers,
        RouteStatus::Same(SameReason::Bypass) => t.route_bypass,
        RouteStatus::Same(SameReason::NaturalPreset) => t.route_natural,
        RouteStatus::Normal => t.route_ok,
    }
}

pub fn update_up_to_date(ver: &str) -> String {
    match lang() {
        Lang::Vi => format!("Bạn đang dùng bản mới nhất ({ver})."),
        Lang::En => format!("You're on the latest version ({ver})."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_err(kind: &'static str, reason: &str) -> EngineError {
        EngineError::BuildStream {
            kind,
            name: "Loa".into(),
            reason: reason.into(),
        }
    }

    #[test]
    fn device_errors_by_cause() {
        // Không đổi ngôn ngữ toàn cục (test chạy song song): kiểm cả hai bản bằng từ khoá.
        {
            let denied = "Access is denied. (0x80070005)";
            let out = engine_error(&build_err("output", denied)).to_lowercase();
            assert!(!out.contains("micro"), "{out}");
            assert!(out.contains(&denied.to_lowercase()), "{out}");
            assert!(out.contains("timbre.log"), "{out}");
            let inp = engine_error(&build_err("input", denied));
            assert!(
                inp.contains("desktop apps") || inp.contains("ứng dụng máy tính"),
                "{inp}"
            );
            let busy = engine_error(&build_err("input", "AUDCLNT_E_DEVICE_IN_USE 0x8889000a"));
            assert!(
                busy.contains("exclusive") || busy.contains("độc quyền"),
                "{busy}"
            );
            let play = engine_error(&EngineError::PlayStream {
                kind: "playback",
                name: "Loa".into(),
                reason: "x".repeat(500),
            });
            assert!(play.len() < 400, "{play}");
        }
    }

    #[test]
    fn percent_is_clamped() {
        assert_eq!(cable_percent(0, 0), 0);
        assert_eq!(cable_percent(50, 100), 50);
        assert_eq!(cable_percent(500, 100), 100);
    }

    fn has_vietnamese_diacritics(s: &str) -> bool {
        s.chars().any(|c| {
            "àáảãạăằắẳẵặâầấẩẫậèéẻẽẹêềếểễệìíỉĩịòóỏõọôồốổỗộơờớởỡợùúủũụưừứửữựỳýỷỹỵđ"
                .contains(c.to_lowercase().next().unwrap_or(c))
        })
    }

    #[test]
    fn english_strings_are_filled_and_free_of_vietnamese() {
        let fields = all_fields(&EN);
        assert!(fields.len() > 100);
        for (name, s) in fields {
            assert!(!s.trim().is_empty(), "en.{name} rỗng");
            // Tên ngôn ngữ luôn viết bằng chính ngôn ngữ đó.
            if name != "lang_vi" {
                assert!(
                    !has_vietnamese_diacritics(s),
                    "en.{name} còn dấu tiếng Việt: {s}"
                );
            }
        }
    }

    #[test]
    fn vietnamese_strings_are_filled_and_differ_from_english_somewhere() {
        let vi = all_fields(&VI);
        let en = all_fields(&EN);
        for (name, s) in &vi {
            assert!(!s.trim().is_empty(), "vi.{name} rỗng");
        }
        let same = vi.iter().zip(&en).filter(|(a, b)| a.1 == b.1).count();
        assert!(same < vi.len() / 4, "quá nhiều chuỗi vi trùng en: {same}");
    }

    #[test]
    fn every_builtin_preset_has_an_english_name() {
        for p in timbre_dsp::builtin_presets() {
            let en = builtin_name_en(&p.id);
            assert!(en.is_some(), "preset {} chưa có tên tiếng Anh", p.id);
            assert!(!has_vietnamese_diacritics(en.unwrap()));
        }
    }

    #[test]
    fn locale_mapping() {
        assert_eq!(lang_from_locale(Some("vi-VN")), Lang::Vi);
        assert_eq!(lang_from_locale(Some("vi")), Lang::Vi);
        assert_eq!(lang_from_locale(Some("VI_VN")), Lang::Vi);
        assert_eq!(lang_from_locale(Some("en-US")), Lang::En);
        assert_eq!(lang_from_locale(Some("fr-FR")), Lang::En);
        assert_eq!(lang_from_locale(None), Lang::En);
    }

    #[test]
    fn explicit_choice_overrides_system() {
        assert_eq!(resolve(LangPref::Vi), Lang::Vi);
        assert_eq!(resolve(LangPref::En), Lang::En);
    }
}
