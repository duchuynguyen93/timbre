//! Trạng thái và logic của app. `render` (view.rs) chỉ vẽ lại từ đây; mọi thay đổi đi qua
//! các method ở đây và gọi `cx.notify()`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::slider::{SliderEvent, SliderState};
use gpui_kit::*;
use timbre_dsp::{
    BandSource, CalibrationState, ChainCommand, ChainParams, DenoiseEngine, LatencyMode, Preset,
    PresetGroup, UserPreset,
};
use timbre_engine::{
    DeviceInfo, ENGINE_RATE, EngineConfig, EngineError, EngineStats, PlaybackHandle, Route,
    find_virtual_cable, is_virtual_device, list_inputs, list_outputs, play_clip,
};
use timbre_platform::hotkey::{Chord, Hotkeys, Key, Mods};
use timbre_platform::instance;
use timbre_platform::tray::{Tray, TrayEvent};
use timbre_platform::update::{self, Release};
use timbre_platform::{autostart, main_window};
use timbre_ui::theme::Scheme;
use timbre_ui::{db_from_peak, theme};

use crate::audition::RenderKey;
use crate::bridge::Session;
use crate::cable_install::{CableFail, CableJob, CableUi};
use crate::files;
use crate::knobs::{self, Knob};
use crate::link::{self, Link, Needed, Outcome, Phase, StartTicket};
use crate::meters::MeterState;
use crate::mic_info::{SilenceWatch, UnderrunWatch};
use crate::presets::{self, UserStore};
use crate::route::{RouteFacts, RouteStatus, select_status};
use crate::settings::{
    ClipEntry, LangPref, MAX_CLIPS, MAX_FAVORITES, MicSettings, Settings, ThemePref,
};
use crate::soundboard::{ClipState, DecodeError};
use crate::texts;
use crate::transfer;
use crate::update_install::{Poll as UpdatePoll, UpdateFail, UpdateJob, UpdateUi};

mod clips;
mod recording;

/// Nhịp poll khi engine chạy (~30 lần/s).
const TICK_RUNNING: Duration = Duration::from_millis(33);
/// Nhịp khi rảnh (hoặc cửa sổ đang ẩn): xử lý lưu trễ, khay, phím tắt; không vẽ lại.
const TICK_IDLE: Duration = Duration::from_millis(100);
/// Lưu cài đặt sau chừng này im lặng kể từ lần chỉnh cuối.
const SAVE_DELAY: Duration = Duration::from_millis(600);
/// Thời gian chờ chuỗi DSP nhận lệnh hiệu chỉnh trước khi bỏ cuộc.
/// Chờ chừng này sau lần chỉnh cuối rồi mới dựng lại bản đã đổi đang nghe.
const AUDITION_DEBOUNCE: Duration = Duration::from_millis(250);
const CALIBRATE_START_TIMEOUT: Duration = Duration::from_secs(2);
/// Nhịp khi đang tải/mở bộ cài mic ảo (đủ mượt cho thanh tiến độ).
const TICK_CABLE: Duration = Duration::from_millis(100);
pub const CALIBRATE_SECONDS: f32 = 5.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Voice,
    Mic,
    Soundboard,
    Devices,
    Settings,
}

impl Tab {
    pub const ALL: [Self; 5] = [
        Self::Voice,
        Self::Mic,
        Self::Soundboard,
        Self::Devices,
        Self::Settings,
    ];

    pub fn from_env(s: &str) -> Option<Self> {
        match s {
            "voice" => Some(Self::Voice),
            "mic" => Some(Self::Mic),
            "soundboard" => Some(Self::Soundboard),
            "devices" => Some(Self::Devices),
            "settings" => Some(Self::Settings),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoticeKind {
    Error,
    Info,
}

/// Thông báo hiện ở banner dưới thanh trên cùng (đỏ cho lỗi, xám cho tin báo).
pub struct Notice {
    pub text: String,
    pub kind: NoticeKind,
}

/// Số thông báo giữ cùng lúc (nhập nhiều file lỗi sẽ báo từng file).
const MAX_NOTICES: usize = 6;

/// Hỏi GitHub lần đầu sau chừng này kể từ lúc mở app, rồi lặp lại mỗi [`UPDATE_EVERY`].
const UPDATE_FIRST_DELAY: Duration = Duration::from_secs(10);
const UPDATE_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// Kết quả lần kiểm tra bản mới gần nhất, hiện cạnh nút "Kiểm tra ngay".
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate,
    Failed,
}

/// Palette thật cho lựa chọn của người dùng và giao diện hiện tại của hệ điều hành.
pub fn scheme_for(pref: ThemePref, system: WindowAppearance) -> Scheme {
    match pref {
        ThemePref::Light => Scheme::Light,
        ThemePref::Dark => Scheme::Dark,
        ThemePref::System => match system {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Scheme::Dark,
            WindowAppearance::Light | WindowAppearance::VibrantLight => Scheme::Light,
        },
    }
}

pub enum CalibUi {
    Idle,
    /// Đã gửi lệnh, chưa thấy chuỗi DSP chuyển sang Running.
    Waiting(Instant),
    Running(f32),
    Done,
    Failed,
}

pub enum DialogState {
    None,
    SavePreset {
        input: Entity<InputState>,
        error: bool,
    },
    Rename {
        id: String,
        input: Entity<InputState>,
        error: bool,
    },
    ConfirmDelete {
        id: String,
        name: String,
    },
    RenameClip {
        id: u32,
        input: Entity<InputState>,
        error: bool,
    },
    /// Lần đầu bấm X: báo Timbre sẽ chạy tiếp ở khay.
    TrayHint,
}

/// Ô phím tắt trong tab Cài đặt.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HotkeySlot {
    ToggleVoice,
    ToggleBypass,
    Favorites,
    /// Dừng mọi clip soundboard.
    StopAll,
    /// Clip soundboard theo id.
    Clip(u32),
}

/// Tag đăng ký phím tắt với platform: 0 = bật/tắt, 1 = A/B, 2 = dừng mọi clip, 10 + n = yêu thích
/// thứ n+1, 1000 + id = clip soundboard.
const TAG_TOGGLE_VOICE: usize = 0;
const TAG_TOGGLE_BYPASS: usize = 1;
const TAG_STOP_ALL: usize = 2;
const TAG_FAVORITE_BASE: usize = 10;
const TAG_CLIP_BASE: usize = 1000;

/// Ô phím tắt ↔ tag. Tag clip phải được nhận trước nhánh yêu thích (nhánh "còn lại").
fn slot_of_tag(tag: usize) -> HotkeySlot {
    match tag {
        TAG_TOGGLE_VOICE => HotkeySlot::ToggleVoice,
        TAG_TOGGLE_BYPASS => HotkeySlot::ToggleBypass,
        TAG_STOP_ALL => HotkeySlot::StopAll,
        t if t >= TAG_CLIP_BASE => HotkeySlot::Clip((t - TAG_CLIP_BASE) as u32),
        _ => HotkeySlot::Favorites,
    }
}

/// Bản thu thử ở phía UI.
#[derive(Clone)]
pub enum RecUi {
    Idle,
    /// 0..1.
    Recording(f32),
    /// Bản GỐC 48 kHz mono và tần số lấy mẫu của mic lúc thu; bản đã đổi dựng lúc nghe (xem `audition`).
    Ready(Arc<[f32]>, u32),
}

/// Nghe lại bản nào của lần thu thử.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Take {
    Original,
    Changed,
}

/// Việc đến từ ngoài cửa sổ (khay, phím tắt, phiên thứ hai).
enum External {
    ToggleVoice,
    ToggleBypass,
    StopAll,
    Clip(u32),
    Favorite(usize),
    Open,
    Quit,
}

/// Cách app được mở.
pub struct Launch {
    /// `--background`: mở thẳng xuống khay, không hiện cửa sổ.
    pub background: bool,
    /// Giữ suốt đời tiến trình để các phiên sau biết đã có phiên đang chạy.
    pub guard: Option<instance::Guard>,
}

/// Mọi thứ cần để dựng một engine, đọc sẵn ở luồng UI rồi chuyển sang luồng nền.
struct StartRequest {
    input: Option<String>,
    output: Option<String>,
    monitor: Option<String>,
    monitor_enabled: bool,
    mode: LatencyMode,
    denoise: DenoiseEngine,
    params: ChainParams,
    bypass: bool,
}

/// Kết quả luồng nền: session (hoặc lỗi) kèm danh sách thiết bị vừa liệt kê.
struct Started {
    result: Result<Session, EngineError>,
    inputs: Vec<DeviceInfo>,
    outputs: Vec<DeviceInfo>,
}

pub struct TimbreApp {
    pub settings: Settings,
    settings_path: std::path::PathBuf,
    store: UserStore,
    user_presets: Vec<UserPreset>,
    /// Dựng sẵn + của người dùng; dựng lại khi kho đổi (render chỉ mượn).
    pub presets: Arc<[Preset]>,
    /// Phần giọng đang chỉnh (phần mic của struct này không dùng).
    pub voice: ChainParams,

    session: Option<Session>,
    link: Link,
    pub bypass: bool,
    /// Chế độ minh hoạ của dev (xem demo.rs).
    demo: bool,
    pub stats: Option<EngineStats>,
    /// (cắt dò được, cắt đang dùng) Hz, đọc ở nhịp poll để render không chạm engine.
    pub cutoffs: (f32, f32),
    pub meter_in: MeterState,
    pub meter_out: MeterState,
    last_tick: Instant,
    params_dirty: bool,
    save_due: Option<Instant>,
    pub notices: Vec<Notice>,
    /// Bản mới trên GitHub chưa bị bỏ qua/đóng (banner "Có Timbre ...").
    pub update: Option<Release>,
    pub update_status: UpdateStatus,
    next_update_check: Option<Instant>,
    pub update_ui: UpdateUi,
    update_job: Option<UpdateJob>,
    /// Demo giả lập nhánh Windows để chụp các trạng thái cập nhật (xem demo::update_mode).
    update_demo: bool,

    pub tab: Tab,
    pub dialog: DialogState,
    pub dialog_focus: FocusHandle,
    pub inputs: Vec<DeviceInfo>,
    pub outputs: Vec<DeviceInfo>,
    pub calib: CalibUi,
    /// Đã có kết quả liệt kê thiết bị đầu tiên (tránh banner "chưa có mic ảo" nháy lúc mở app).
    pub devices_loaded: bool,
    pub cable_ui: CableUi,
    cable_job: Option<CableJob>,
    /// Demo giả lập nhánh Windows (xem demo::cable_mode).
    cable_demo: bool,

    tray: Option<Tray>,
    hotkeys: Option<Hotkeys>,
    /// Cảnh báo cạnh từng ô phím tắt (theo [`HotkeySlot::index`]).
    hotkey_warn: HashMap<HotkeySlot, &'static str>,
    pub capturing: Option<HotkeySlot>,
    /// Ô phím tắt vừa sửa gần nhất (để cảnh báo trùng rơi vào ô mới sửa).
    last_edited: Option<HotkeySlot>,
    pub capture_focus: FocusHandle,
    instance: Option<instance::Guard>,
    /// Cửa sổ đang ẩn xuống khay: timer thôi vẽ lại.
    hidden: bool,
    quitting: bool,
    pub autostart_on: bool,

    pub sliders: Vec<(Knob, Entity<SliderState>)>,
    /// Slider âm lượng của từng clip soundboard (theo id).
    pub clip_sliders: Vec<(u32, Entity<SliderState>)>,
    pub clip_states: HashMap<u32, ClipState>,
    /// Clip đang phát trong mixer (cập nhật theo ring trả về của luồng audio).
    pub clips_playing: HashSet<u32>,
    /// Phát riêng ra tai nghe (tuỳ chọn "Phát cả vào tai nghe của tôi").
    local_play: Vec<(u32, PlaybackHandle)>,
    pub rec_ui: RecUi,
    listening: Option<(Take, PlaybackHandle)>,
    /// Tăng mỗi lần dừng/đổi việc nghe: kết quả dựng của thế hệ cũ bị bỏ.
    take_gen: u64,
    /// Đang dựng bản đã đổi ở luồng nền (nút hiện "Đang xử lý…").
    pub rendering: bool,
    render_cache: Option<(RenderKey, Arc<[f32]>)>,
    /// Đến lúc này mà vẫn đang nghe bản đã đổi thì dựng lại với tham số mới.
    audition_due: Option<Instant>,
    underrun: UnderrunWatch,
    silence: SilenceWatch,
    /// Thiết bị thật engine đang mở (có khi đang chạy; thẻ "Giọng của bạn đang đi").
    pub route: Option<Route>,
    /// Mic im hoàn toàn liên tục vài giây.
    pub no_signal: bool,
    /// Bộ lọc Tốt đang tụt nhịp liên tục (máy yếu).
    pub denoise_overloaded: bool,
    pub scroll_voice: ScrollHandle,
    pub scroll_mic: ScrollHandle,
    pub scroll_devices: ScrollHandle,
    pub scroll_settings: ScrollHandle,
    pub scroll_soundboard: ScrollHandle,
    pub scroll_presets: ScrollHandle,
    _subs: Vec<Subscription>,
}

impl TimbreApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>, launch: Launch) -> Self {
        let dir = files::config_dir();
        let settings_path = dir.join("settings.json");
        let settings = Settings::load(&settings_path);
        let store = UserStore::new(dir.join("presets"));
        let user_presets = store.load_all();
        let all: Arc<[Preset]> = presets::all_presets(&user_presets).into();
        let voice = match all.iter().find(|p| p.id == settings.preset_id) {
            // Giữ giá trị đã chỉnh dở nếu id còn tồn tại; id mất thì quay về preset gốc.
            Some(_) => presets::voice_part(&settings.voice),
            None => ChainParams::default(),
        };
        let mut settings = settings;
        if !all.iter().any(|p| p.id == settings.preset_id) {
            settings.preset_id = crate::settings::DEFAULT_PRESET.to_owned();
        }

        let mut this = Self {
            settings,
            settings_path,
            store,
            user_presets,
            presets: all,
            voice,
            session: None,
            link: Link::new(),
            bypass: false,
            demo: crate::demo::enabled(),
            stats: None,
            cutoffs: (0.0, 0.0),
            meter_in: MeterState::new(theme::METER_MIN_DB),
            meter_out: MeterState::new(theme::METER_MIN_DB),
            last_tick: Instant::now(),
            params_dirty: false,
            save_due: None,
            notices: Vec::new(),
            update: None,
            update_status: UpdateStatus::Idle,
            next_update_check: Some(Instant::now() + UPDATE_FIRST_DELAY),
            update_ui: UpdateUi::Idle,
            update_job: None,
            update_demo: false,
            tab: Tab::Voice,
            dialog: DialogState::None,
            dialog_focus: cx.focus_handle(),
            inputs: Vec::new(),
            outputs: Vec::new(),
            calib: CalibUi::Idle,
            devices_loaded: false,
            cable_ui: CableUi::Idle,
            cable_job: None,
            cable_demo: false,
            tray: None,
            hotkeys: None,
            hotkey_warn: HashMap::new(),
            capturing: None,
            last_edited: None,
            capture_focus: cx.focus_handle(),
            instance: launch.guard,
            hidden: launch.background,
            quitting: false,
            autostart_on: false,
            sliders: Vec::new(),
            clip_sliders: Vec::new(),
            clip_states: HashMap::new(),
            clips_playing: HashSet::new(),
            local_play: Vec::new(),
            rec_ui: RecUi::Idle,
            listening: None,
            take_gen: 0,
            rendering: false,
            render_cache: None,
            audition_due: None,
            underrun: UnderrunWatch::default(),
            silence: SilenceWatch::default(),
            route: None,
            no_signal: false,
            denoise_overloaded: false,
            scroll_voice: ScrollHandle::new(),
            scroll_mic: ScrollHandle::new(),
            scroll_devices: ScrollHandle::new(),
            scroll_settings: ScrollHandle::new(),
            scroll_soundboard: ScrollHandle::new(),
            scroll_presets: ScrollHandle::new(),
            _subs: Vec::new(),
        };

        if this.demo {
            this.link = Link::forced(crate::demo::phase());
            crate::demo::apply_settings(&mut this);
            if let Some(ui) = crate::demo::cable_mode() {
                this.cable_demo = true;
                this.cable_ui = ui;
            }
        }
        texts::set_lang(texts::resolve(this.settings.language));
        if this.demo
            && let Some(ui) = crate::demo::update_mode()
        {
            this.update = Some(crate::demo::release());
            this.update_demo = true;
            this.update_ui = ui;
        }
        let merged = this.merged();
        for knob in knobs::ALL {
            let (min, max, step) = knob.range();
            let state = cx.new(|_| {
                // Thứ tự min/max quan trọng: mỗi lần đặt, GPUI kẹp giá trị theo cặp (min, max) hiện có
                // (mặc định 0..100), nên khoảng nằm trên 100 phải đặt max trước.
                let s = SliderState::new().step(step);
                let s = if min > 0.0 {
                    s.max(max).min(min)
                } else {
                    s.min(min).max(max)
                };
                s.default_value(knob.get(&merged))
            });
            let sub = cx.subscribe(&state, move |this, _, ev: &SliderEvent, cx| match ev {
                SliderEvent::Change(v) => this.on_knob(knob, v.end(), cx),
                SliderEvent::Release(_) => this.save_soon(),
            });
            this._subs.push(sub);
            this.sliders.push((knob, state));
        }
        this.init_clips(cx);

        let size_sub = cx.observe_window_bounds(window, |this, window, _| {
            let s = window.bounds().size;
            this.settings.window = Some((f32::from(s.width), f32::from(s.height)));
            this.save_soon();
        });
        this._subs.push(size_sub);

        if let Some(tab) = std::env::var("TIMBRE_TAB")
            .ok()
            .and_then(|s| Tab::from_env(&s))
        {
            this.tab = tab;
        }
        this.apply_scheme(window, cx);
        let weak = cx.weak_entity();
        let appearance_sub = window.observe_window_appearance(move |window, app| {
            let _ = weak.update(app, |this, cx| this.on_appearance_changed(window, cx));
        });
        this._subs.push(appearance_sub);
        if this.demo && this.link.phase() == Phase::Running {
            this.stats = Some(crate::demo::stats());
            this.cutoffs = (3_800.0, 3_800.0);
            this.meter_in.level_db = -21.0;
            this.meter_in.hold_db = -9.0;
            this.meter_out.level_db = -15.0;
            this.meter_out.hold_db = -5.0;
        }
        if this.demo {
            crate::demo::apply_runtime(&mut this);
        }
        this.prune_favorites();
        this.setup_background(window, cx);
        this.refresh_devices(cx);
        this.start_timer(window, cx);
        if !this.demo && this.settings.auto_voice_on_start && this.settings.last_voice_on {
            this.auto_turn_on(cx);
        }
        this
    }

    /// Khay, phím tắt, nút X ẩn xuống khay, khởi động cùng máy. Gọi một lần lúc dựng, trên luồng chính.
    fn setup_background(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match Tray::new(crate::assets::TRAY_ICON_PNG, &texts::tray_labels()) {
            Ok(t) => self.tray = Some(t),
            Err(e) => log::warn!("không tạo được khay hệ thống: {e}"),
        }
        match Hotkeys::new() {
            Ok(h) => self.hotkeys = Some(h),
            Err(e) => log::warn!("phím tắt toàn cục không dùng được: {e}"),
        }
        self.apply_hotkeys();
        self.sync_tray_favorites();

        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |window, app| {
            weak.update(app, |this, cx| this.on_close_requested(window, cx))
                .unwrap_or(true)
        });

        if self.demo {
            return;
        }
        if autostart::supported() {
            self.autostart_on = autostart::is_enabled();
            if self.autostart_on {
                // Làm mới shortcut: nếu exe đã được dời chỗ thì nó trỏ lại đúng.
                self.write_autostart(true);
            }
        }
    }

    // ---- truy vấn thuần ------------------------------------------------------------------

    /// Tham số thực gửi xuống chuỗi.
    pub fn merged(&self) -> ChainParams {
        presets::merge(&self.voice, &self.settings.mic)
    }

    /// Engine đang chạy thật (hoặc demo giả lập chạy).
    pub fn running(&self) -> bool {
        self.link.phase() == Phase::Running
    }

    pub fn phase(&self) -> Phase {
        self.link.phase()
    }

    pub fn current_preset(&self) -> Option<&Preset> {
        self.presets
            .iter()
            .find(|p| p.id == self.settings.preset_id)
    }

    pub fn is_modified(&self) -> bool {
        self.current_preset()
            .is_some_and(|p| presets::is_modified(&self.voice, &p.params))
    }

    /// Đang chọn preset "Giọng gốc" và chưa chỉnh gì.
    pub fn natural_selected(&self) -> bool {
        self.settings.preset_id == crate::settings::DEFAULT_PRESET && !self.is_modified()
    }

    /// Bản thu "đã đổi" có giống hệt bản gốc không, và vì sao (để cảnh báo ở thẻ thu thử).
    pub fn changed_equals_original(&self) -> Option<texts::SameReason> {
        if self.bypass {
            Some(texts::SameReason::Bypass)
        } else if self.natural_selected() {
            Some(texts::SameReason::NaturalPreset)
        } else {
            None
        }
    }

    /// Dòng trạng thái của thẻ "Giọng của bạn đang đi"; `None` khi chưa chạy (không có đường đi).
    pub fn route_status(&self) -> Option<RouteStatus> {
        let route = self.route.as_ref()?;
        Some(select_status(RouteFacts {
            mic_chosen_virtual: self
                .settings
                .input
                .as_deref()
                .is_some_and(is_virtual_device),
            silent: self.no_signal,
            output_virtual: is_virtual_device(&route.output),
            same: self.changed_equals_original(),
        }))
    }

    /// Núm này đã khác preset gốc chưa (chỉ với núm giọng).
    pub fn knob_modified(&self, knob: Knob) -> bool {
        !knob.is_mic()
            && self
                .current_preset()
                .is_some_and(|p| knob.get(&self.voice) != knob.get(&p.params))
    }

    #[expect(
        clippy::expect_used,
        reason = "`sliders` is built with one entry per Knob at construction"
    )]
    pub fn slider(&self, knob: Knob) -> &Entity<SliderState> {
        &self
            .sliders
            .iter()
            .find(|(k, _)| *k == knob)
            .expect("every knob has a slider")
            .1
    }

    pub fn is_user_preset(&self) -> bool {
        self.current_preset()
            .is_some_and(|p| p.group == PresetGroup::User)
    }

    pub fn tab_tint(&self) -> Hsla {
        if self.tab == Tab::Mic {
            theme::clear()
        } else {
            theme::signal()
        }
    }

    /// Thiết bị thu đang chọn (hoặc mặc định hệ thống).
    pub fn selected_input(&self) -> Option<&DeviceInfo> {
        match &self.settings.input {
            Some(name) => self.inputs.iter().find(|d| &d.name == name),
            None => self.inputs.iter().find(|d| d.is_default),
        }
    }

    pub fn cable(&self) -> Option<&DeviceInfo> {
        find_virtual_cable(&self.outputs)
    }

    /// Có nút "Cài mic ảo" không: chỉ Windows (demo giả lập được).
    pub fn cable_install_supported(&self) -> bool {
        cfg!(windows) || self.cable_demo
    }

    /// Banner đầu cửa sổ: chưa thấy cáp, cài được, chưa đóng, và không đang ở tab Thiết bị.
    pub fn show_cable_banner(&self) -> bool {
        self.devices_loaded
            && self.cable().is_none()
            && self.cable_install_supported()
            && !self.settings.cable_banner_dismissed
            && self.tab != Tab::Devices
    }

    // ---- thay đổi state ------------------------------------------------------------------

    pub fn set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.end_capture(cx);
        self.tab = tab;
        theme::tint_sliders(cx, self.tab_tint());
        cx.notify();
    }

    fn save_soon(&mut self) {
        self.save_due = Some(Instant::now() + SAVE_DELAY);
    }

    fn mark_params(&mut self) {
        self.params_dirty = true;
        self.save_soon();
        if self.auditioning() {
            self.audition_due = Some(Instant::now() + AUDITION_DEBOUNCE);
        }
    }

    fn save_now(&mut self, cx: &mut Context<Self>) {
        self.save_due = None;
        if self.demo {
            return;
        }
        self.settings.voice = self.voice;
        if let Err(e) = self.settings.save(&self.settings_path) {
            log::warn!("không lưu được settings.json: {e}");
            self.push_notice(
                NoticeKind::Error,
                texts::t().settings_save_failed.to_owned(),
            );
            cx.notify();
        }
    }

    /// Slider đổi giá trị.
    fn on_knob(&mut self, knob: Knob, v: f32, cx: &mut Context<Self>) {
        if knob.is_mic() {
            let mut p = self.merged();
            knob.set(&mut p, v);
            self.settings.mic = MicSettings::from_params(&p.clamped());
        } else {
            knob.set(&mut self.voice, v);
            self.voice = presets::voice_part(&self.voice.clamped());
        }
        self.mark_params();
        cx.notify();
    }

    /// Đặt lại vị trí mọi slider theo giá trị hiện tại (sau khi áp preset/hiệu chỉnh).
    fn sync_sliders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let merged = self.merged();
        for (knob, state) in &self.sliders {
            let v = knob.get(&merged);
            state.update(cx, |s, cx| s.set_value(v, window, cx));
        }
    }

    pub fn select_preset(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.presets.iter().find(|p| p.id == id) else {
            return;
        };
        self.voice = presets::voice_part(&p.params);
        self.settings.preset_id = id.to_owned();
        self.sync_sliders(window, cx);
        self.mark_params();
        cx.notify();
    }

    pub fn restore_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.settings.preset_id.clone();
        self.select_preset(&id, window, cx);
    }

    pub fn set_walkie(&mut self, on: bool, cx: &mut Context<Self>) {
        self.voice.walkie = on;
        self.mark_params();
        cx.notify();
    }

    pub fn set_clear_enabled(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.mic.clear.enabled = on;
        self.mark_params();
        cx.notify();
    }

    pub fn set_band_source(&mut self, source: BandSource, cx: &mut Context<Self>) {
        self.settings.mic.clear.source = source;
        self.mark_params();
        cx.notify();
    }

    pub fn set_denoise(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.mic.denoise = on;
        self.mark_params();
        cx.notify();
    }

    /// Nhẹ ↔ Tốt: độ trễ khác nhau nên phải dựng lại chuỗi (ở luồng nền, như lúc bật).
    pub fn set_denoise_engine(&mut self, engine: DenoiseEngine, cx: &mut Context<Self>) {
        if self.settings.denoise_engine == engine {
            return;
        }
        self.settings.denoise_engine = engine;
        self.save_soon();
        self.restart_if_running(cx);
        cx.notify();
    }

    pub fn reset_calibration(&mut self, cx: &mut Context<Self>) {
        self.settings.mic.clear.eq_gains_db = [0.0; 7];
        self.calib = CalibUi::Idle;
        self.mark_params();
        cx.notify();
    }

    pub fn set_bypass(&mut self, on: bool, cx: &mut Context<Self>) {
        self.bypass = on;
        if let Some(s) = &mut self.session {
            s.send(ChainCommand::SetBypass(on));
        }
        cx.notify();
    }

    pub fn dismiss_notice(&mut self, i: usize, cx: &mut Context<Self>) {
        if i < self.notices.len() {
            self.notices.remove(i);
        }
        cx.notify();
    }

    pub fn dismiss_cable_banner(&mut self, cx: &mut Context<Self>) {
        self.settings.cable_banner_dismissed = true;
        self.save_soon();
        cx.notify();
    }

    /// Bấm "Cài mic ảo": tải + kiểm + giải nén rồi mở Explorer chỉ vào bộ cài, trên thread nền.
    pub fn install_cable(&mut self, cx: &mut Context<Self>) {
        if self.demo || self.cable_job.is_some() || !self.cable_install_supported() {
            return;
        }
        match CableJob::start() {
            Ok(job) => {
                self.cable_job = Some(job);
                self.cable_ui = CableUi::Downloading {
                    done: 0,
                    total: timbre_platform::cable::PACK_SIZE,
                };
            }
            Err(e) => {
                log::warn!("không tạo được thread cài VB-Cable: {e}");
                self.cable_ui = CableUi::Failed(CableFail::Other);
            }
        }
        cx.notify();
    }

    pub fn cancel_cable_install(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = &self.cable_job {
            job.cancel();
        }
        cx.notify();
    }

    pub fn open_url(&self, cx: &mut Context<Self>, url: &str) {
        cx.open_url(url);
    }

    pub fn push_notice(&mut self, kind: NoticeKind, text: String) {
        self.notices.push(Notice { text, kind });
        if self.notices.len() > MAX_NOTICES {
            self.notices.remove(0);
        }
    }

    // ---- giao diện sáng/tối, ngôn ngữ -----------------------------------------------------

    /// Chọn palette theo cài đặt (và giao diện hiện tại của hệ điều hành), rồi vẽ lại.
    pub fn apply_scheme(&mut self, window: &Window, cx: &mut Context<Self>) {
        let scheme = scheme_for(self.settings.theme, window.appearance());
        theme::apply(cx, scheme);
        theme::tint_sliders(cx, self.tab_tint());
        cx.notify();
    }

    pub fn set_theme(&mut self, pref: ThemePref, window: &Window, cx: &mut Context<Self>) {
        self.settings.theme = pref;
        self.save_soon();
        self.apply_scheme(window, cx);
    }

    /// Hệ điều hành đổi sáng/tối: chỉ ảnh hưởng khi đang để "Theo hệ thống".
    fn on_appearance_changed(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.settings.theme == ThemePref::System {
            self.apply_scheme(window, cx);
        }
    }

    /// Đổi ngôn ngữ áp ngay: chuỗi trong view đọc lại ở lần vẽ kế, menu khay cập nhật tại đây.
    pub fn set_language(&mut self, pref: LangPref, cx: &mut Context<Self>) {
        self.settings.language = pref;
        texts::set_lang(texts::resolve(pref));
        if let Some(t) = &self.tray {
            t.set_labels(&texts::tray_labels());
        }
        self.sync_tray_favorites();
        self.save_soon();
        cx.notify();
    }

    // ---- bản mới ---------------------------------------------------------------------------

    fn spawn_update_check(&mut self, manual: bool, cx: &mut Context<Self>) {
        if self.update_status == UpdateStatus::Checking {
            return;
        }
        self.update_status = UpdateStatus::Checking;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async { update::check_latest(env!("CARGO_PKG_VERSION")) })
                .await;
            let _ = this.update(cx, |this, cx| this.on_update_checked(res, manual, cx));
        })
        .detach();
    }

    fn on_update_checked(
        &mut self,
        res: Result<Option<Release>, update::UpdateError>,
        manual: bool,
        cx: &mut Context<Self>,
    ) {
        self.next_update_check = Some(Instant::now() + UPDATE_EVERY);
        self.update_status = UpdateStatus::Idle;
        if self.update_job.is_some() {
            // Đang tải: không thay bản đang hiện giữa chừng.
            cx.notify();
            return;
        }
        match res {
            Ok(Some(r)) => {
                // Kiểm tự động không nhắc lại bản đã bỏ qua; bấm "Kiểm tra ngay" thì vẫn cho thấy.
                let skipped = self.settings.skipped_update.as_deref() == Some(r.version.as_str());
                if manual || !skipped {
                    if self.update.as_ref().map(|u| &u.version) != Some(&r.version) {
                        self.update_ui = UpdateUi::Idle;
                    }
                    self.update = Some(r);
                }
            }
            Ok(None) => {
                self.update = None;
                self.update_status = UpdateStatus::UpToDate;
            }
            Err(e) => {
                log::info!("không kiểm tra được bản mới: {e}");
                if manual {
                    self.update_status = UpdateStatus::Failed;
                }
            }
        }
        cx.notify();
    }

    pub fn check_updates_now(&mut self, cx: &mut Context<Self>) {
        if !self.demo {
            self.spawn_update_check(true, cx);
        }
    }

    pub fn set_auto_update(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.auto_update_check = on;
        if on {
            self.next_update_check = Some(Instant::now());
        }
        self.save_soon();
        cx.notify();
    }

    pub fn open_update_page(&self, cx: &mut Context<Self>) {
        if let Some(r) = &self.update {
            cx.open_url(&r.url);
        }
    }

    /// Bản mới có bộ cài tải được và máy này chạy được nó (Windows; demo giả lập được).
    pub fn update_install_supported(&self) -> bool {
        (cfg!(windows) || self.update_demo)
            && self.update.as_ref().is_some_and(|r| r.installer.is_some())
    }

    /// Đang tải/cài: nút khác bị khoá.
    pub fn update_busy(&self) -> bool {
        matches!(
            self.update_ui,
            UpdateUi::Downloading { .. } | UpdateUi::Installing
        )
    }

    /// Bấm "Cập nhật": tải bộ cài + kiểm SHA-256 + chạy nó rồi thoát (thread nền, xem
    /// `update_install`). Không có bộ cài tải được hoặc không phải Windows thì mở trang tải như trước; bản portable cũng mở
    /// trang tải, kèm thông báo.
    pub fn start_update(&mut self, cx: &mut Context<Self>) {
        if self.demo || self.update_job.is_some() {
            return;
        }
        let Some(release) = &self.update else { return };
        let Some(installer) = release.installer.clone().filter(|_| cfg!(windows)) else {
            cx.open_url(&release.url);
            return;
        };
        if update::current_install_kind() == update::InstallKind::Portable {
            cx.open_url(&release.url);
            self.push_notice(NoticeKind::Info, texts::t().update_portable.to_owned());
            cx.notify();
            return;
        }
        let size = installer.size;
        match UpdateJob::start(installer) {
            Ok(job) => {
                self.update_job = Some(job);
                self.update_ui = UpdateUi::Downloading {
                    done: 0,
                    total: size,
                };
            }
            Err(e) => {
                log::warn!("không tạo được thread cập nhật: {e}");
                self.update_ui = UpdateUi::Failed(UpdateFail::Other);
            }
        }
        cx.notify();
    }

    pub fn cancel_update(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = &self.update_job {
            job.cancel();
        }
        cx.notify();
    }

    /// Đọc tiến độ job cập nhật. Bộ cài đã chạy thì lưu rồi thoát hẳn (cùng đường với "Thoát" ở khay)
    /// để bộ cài ghi đè được file và mở lại Timbre.
    fn tick_update(&mut self, cx: &mut Context<Self>) {
        let Some(job) = &self.update_job else { return };
        let ui = match job.poll() {
            UpdatePoll::Running(ui) => ui,
            UpdatePoll::Ended(ui) => {
                self.update_job = None;
                ui
            }
            UpdatePoll::Launched => {
                self.update_job = None;
                self.update_ui = UpdateUi::Installing;
                self.quit_app(cx);
                return;
            }
        };
        if ui != self.update_ui {
            self.update_ui = ui;
            cx.notify();
        }
    }

    pub fn skip_update(&mut self, cx: &mut Context<Self>) {
        if self.update_busy() {
            return;
        }
        self.update_ui = UpdateUi::Idle;
        if let Some(r) = self.update.take() {
            self.settings.skipped_update = Some(r.version);
            self.save_soon();
        }
        cx.notify();
    }

    /// Đóng banner đến lần kiểm tra sau (không "bỏ qua bản này").
    pub fn dismiss_update(&mut self, cx: &mut Context<Self>) {
        if self.update_busy() {
            return;
        }
        self.update = None;
        self.update_ui = UpdateUi::Idle;
        cx.notify();
    }

    // ---- xuất/nhập preset ------------------------------------------------------------------

    /// "Xuất…": hộp thoại lưu file, rồi ghi ở luồng nền.
    pub fn export_current(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self
            .current_preset()
            .filter(|p| p.group == PresetGroup::User)
        else {
            return;
        };
        let preset = UserPreset {
            id: p.id.clone(),
            name: p.name.clone(),
            params: p.params,
        };
        let dir = dirs::document_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(std::env::temp_dir);
        let rx = cx.prompt_for_new_path(&dir, Some(&transfer::suggested_file_name(&preset.name)));
        cx.spawn(async move |this, cx| {
            let path = match rx.await {
                Ok(Ok(Some(path))) => transfer::ensure_extension(path),
                Ok(Ok(None)) => return,
                _ => {
                    let _ = this.update(cx, |this, cx| {
                        this.push_notice(NoticeKind::Error, texts::file_dialog_failed().to_owned());
                        cx.notify();
                    });
                    return;
                }
            };
            let name = preset.name.clone();
            let res = cx
                .background_executor()
                .spawn(async move { transfer::export_to(&preset, &path) })
                .await;
            let _ = this.update(cx, |this, cx| {
                match res {
                    Ok(()) => this.push_notice(NoticeKind::Info, texts::export_done(&name)),
                    Err(e) => {
                        log::warn!("không xuất được preset: {e}");
                        this.push_notice(NoticeKind::Error, texts::export_failed(&e));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// "Nhập preset…": chọn nhiều file, đọc + ghi ở luồng nền; lỗi từng file báo riêng.
    pub fn import_presets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let paths = match rx.await {
                Ok(Ok(Some(paths))) if !paths.is_empty() => paths,
                Ok(Ok(_)) => return,
                _ => {
                    let _ = this.update(cx, |this, cx| {
                        this.push_notice(NoticeKind::Error, texts::file_dialog_failed().to_owned());
                        cx.notify();
                    });
                    return;
                }
            };
            let Ok((store, existing)) = this.update(cx, |this, _| {
                (this.store.clone(), this.user_presets.clone())
            }) else {
                return;
            };
            let outcomes = cx
                .background_executor()
                .spawn(async move { transfer::import_files(&paths, &store, &existing) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.finish_import(outcomes, window, cx);
            });
        })
        .detach();
    }

    fn finish_import(
        &mut self,
        outcomes: Vec<transfer::Outcome>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut imported = Vec::new();
        let mut errors = Vec::new();
        for o in outcomes {
            match o.result {
                Ok(p) => imported.push(p.id),
                Err(e) => errors.push(texts::import_failed(&o.file, &e)),
            }
        }
        if !imported.is_empty() {
            self.reload_presets();
            self.push_notice(NoticeKind::Info, texts::import_done(imported.len()));
            if let Some(last) = imported.last() {
                self.select_preset(last, window, cx);
            }
        }
        for text in errors {
            self.push_notice(NoticeKind::Error, text);
        }
        cx.notify();
    }

    // ---- thiết bị ------------------------------------------------------------------------

    pub fn refresh_devices(&mut self, cx: &mut Context<Self>) {
        if self.demo {
            (self.inputs, self.outputs) = crate::demo::devices(!self.cable_demo);
            self.devices_loaded = true;
            cx.notify();
            return;
        }
        cx.spawn(async move |this, cx| {
            let (ins, outs) = cx
                .background_executor()
                .spawn(async { (list_inputs(), list_outputs()) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.inputs = ins;
                this.outputs = outs;
                this.devices_loaded = true;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_input(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        self.settings.input = name;
        self.save_soon();
        self.restart_if_running(cx);
        cx.notify();
    }

    pub fn set_output(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        self.settings.output = name;
        self.save_soon();
        self.restart_if_running(cx);
        cx.notify();
    }

    pub fn set_monitor_device(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        self.settings.monitor = name;
        self.save_soon();
        if self.settings.monitor_enabled {
            self.restart_if_running(cx);
        }
        cx.notify();
    }

    pub fn set_monitor_enabled(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.monitor_enabled = on;
        self.save_soon();
        self.restart_if_running(cx);
        cx.notify();
    }

    pub fn set_latency_mode(&mut self, mode: LatencyMode, cx: &mut Context<Self>) {
        self.settings.latency_mode = mode;
        self.save_soon();
        self.restart_if_running(cx);
        cx.notify();
    }

    // ---- engine --------------------------------------------------------------------------

    /// Nút "Đổi giọng": bật nếu đang tắt, tắt nếu đang bật/khởi động/chờ thiết bị.
    pub fn toggle_engine(&mut self, cx: &mut Context<Self>) {
        if self.demo {
            return;
        }
        if self.link.wanted() {
            self.turn_off(cx);
        } else {
            self.turn_on(cx);
        }
        cx.notify();
    }

    fn turn_on(&mut self, cx: &mut Context<Self>) {
        self.notices.clear();
        if let Some(ticket) = self.link.press_on() {
            self.settings.last_voice_on = true;
            self.save_soon();
            self.spawn_start(ticket, None, cx);
        }
    }

    /// Tự bật lúc mở app: thiết bị chưa sẵn thì ở lại "Đang chờ thiết bị…".
    fn auto_turn_on(&mut self, cx: &mut Context<Self>) {
        if let Some(ticket) = self.link.auto_on() {
            self.spawn_start(ticket, None, cx);
        }
    }

    fn turn_off(&mut self, cx: &mut Context<Self>) {
        if self.link.press_off() {
            self.drop_runtime(cx);
        }
        self.settings.last_voice_on = false;
        self.save_soon();
    }

    /// Bỏ session hiện có (nếu có) và đưa trạng thái đo về rỗng. Session dừng ở luồng nền.
    fn drop_runtime(&mut self, cx: &mut Context<Self>) {
        if let Some(old) = self.session.take() {
            Self::drop_in_background(old, cx);
        }
        self.reset_readouts();
    }

    fn reset_readouts(&mut self) {
        self.stats = None;
        self.cutoffs = (0.0, 0.0);
        self.calib = CalibUi::Idle;
        self.underrun.reset();
        self.silence.reset();
        self.no_signal = false;
        self.route = None;
        self.denoise_overloaded = false;
        // Session mới nghĩa là mixer mới: clip cũ không còn phát; lần thu dở dang mất theo.
        self.clips_playing.clear();
        self.local_play.clear();
        if matches!(self.rec_ui, RecUi::Recording(_)) {
            self.rec_ui = RecUi::Idle;
        }
    }

    /// `Engine::drop` chờ luồng audio dừng hẳn: để luồng nền làm, UI không khựng.
    fn drop_in_background(session: Session, cx: &mut Context<Self>) {
        cx.background_spawn(async move { drop(session) }).detach();
    }

    /// Đổi thiết bị / chế độ độ trễ / nghe lại khi đang bật: dựng lại engine với cài đặt mới.
    fn restart_if_running(&mut self, cx: &mut Context<Self>) {
        // Chế độ minh hoạ giả lập "đang chạy" mà không có session: dựng lại sẽ mở mic thật.
        if self.demo {
            return;
        }
        if let Some(ticket) = self.link.restart() {
            let old = self.session.take();
            self.reset_readouts();
            self.spawn_start(ticket, old, cx);
            cx.notify();
        }
    }

    fn start_request(&self) -> StartRequest {
        StartRequest {
            input: self.settings.input.clone(),
            output: self.settings.output.clone(),
            monitor: self.settings.monitor.clone(),
            monitor_enabled: self.settings.monitor_enabled,
            mode: self.settings.latency_mode,
            denoise: self.settings.denoise_engine,
            params: self.merged(),
            bypass: self.bypass,
        }
    }

    /// Dựng engine ở luồng nền (mở thiết bị có thể mất cả giây). `old` là session cũ cần đóng trước
    /// khi mở lại cùng thiết bị. Liệt kê thiết bị cũng ở đó để chọn cáp ảo theo danh sách mới nhất.
    fn spawn_start(&mut self, ticket: StartTicket, old: Option<Session>, cx: &mut Context<Self>) {
        let req = self.start_request();
        cx.spawn(async move |this, cx| {
            let done = cx
                .background_executor()
                .spawn(async move {
                    drop(old);
                    let inputs = list_inputs();
                    let outputs = list_outputs();
                    let output = req
                        .output
                        .or_else(|| find_virtual_cable(&outputs).map(|d| d.name.clone()));
                    let config = EngineConfig {
                        input: req.input,
                        output,
                        monitor: req.monitor,
                        monitor_enabled: req.monitor_enabled,
                        ..EngineConfig::default()
                    };
                    let result =
                        Session::start(config, req.mode, req.denoise, req.params, req.bypass);
                    Started {
                        result,
                        inputs,
                        outputs,
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| this.on_started(ticket, done, cx));
        })
        .detach();
    }

    fn on_started(&mut self, ticket: StartTicket, done: Started, cx: &mut Context<Self>) {
        self.inputs = done.inputs;
        self.outputs = done.outputs;
        self.devices_loaded = true;
        let outcome = self
            .link
            .started(ticket.generation, done.result.is_ok(), Instant::now());
        match (outcome, done.result) {
            (Outcome::Running, Ok(mut session)) => {
                // Chỉnh trong lúc chờ khởi động thì gửi lại; lệnh bypass cũng vậy.
                session.send(ChainCommand::SetBypass(self.bypass));
                self.route = Some(session.engine.route());
                self.session = Some(session);
                self.params_dirty = true;
                self.last_tick = Instant::now();
            }
            (Outcome::Stale, Ok(session)) => Self::drop_in_background(session, cx),
            (Outcome::FailedManual, Err(e)) => {
                log::warn!("không bật được engine: {e}");
                self.push_notice(NoticeKind::Error, texts::engine_error(&e));
            }
            (Outcome::FailedAuto, Err(e)) => log::info!("chưa nối lại được thiết bị: {e}"),
            _ => {}
        }
        cx.notify();
    }

    /// Đang chờ thiết bị: liệt kê ở luồng nền, đủ thì dựng lại engine.
    fn spawn_probe(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let (ins, outs) = cx
                .background_executor()
                .spawn(async { (list_inputs(), list_outputs()) })
                .await;
            let _ = this.update(cx, |this, cx| this.on_probed(ins, outs, cx));
        })
        .detach();
    }

    fn on_probed(&mut self, ins: Vec<DeviceInfo>, outs: Vec<DeviceInfo>, cx: &mut Context<Self>) {
        let need = Needed {
            input: self.settings.input.as_deref(),
            output: self.settings.output.as_deref(),
            monitor: self.settings.monitor.as_deref(),
            monitor_enabled: self.settings.monitor_enabled,
        };
        let present = link::devices_present(&need, &ins, &outs);
        self.inputs = ins;
        self.outputs = outs;
        self.devices_loaded = true;
        if let Some(ticket) = self.link.probed(present) {
            self.spawn_start(ticket, None, cx);
        }
        cx.notify();
    }

    // ---- hiệu chỉnh ----------------------------------------------------------------------

    pub fn start_calibration(&mut self, cx: &mut Context<Self>) {
        let Some(s) = &mut self.session else { return };
        if s.send(ChainCommand::StartCalibration {
            seconds: CALIBRATE_SECONDS,
        }) {
            self.calib = CalibUi::Waiting(Instant::now());
        }
        cx.notify();
    }

    pub fn cancel_calibration(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = &mut self.session {
            s.send(ChainCommand::CancelCalibration);
        }
        self.calib = CalibUi::Idle;
        cx.notify();
    }

    // ---- preset của tôi ------------------------------------------------------------------

    fn name_input(
        &self,
        initial: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let initial = initial.to_owned();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(texts::t().dlg_name_placeholder)
                .default_value(initial)
        });
        input.update(cx, |i, cx| i.focus(window, cx));
        input
    }

    pub fn open_save_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_capture(cx);
        let input = self.name_input("", window, cx);
        let sub = cx.subscribe(&input, |this, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.confirm_save_preset(cx);
            }
        });
        self._subs.push(sub);
        self.dialog = DialogState::SavePreset {
            input,
            error: false,
        };
        cx.notify();
    }

    pub fn open_rename_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_capture(cx);
        let Some(p) = self
            .current_preset()
            .filter(|p| p.group == PresetGroup::User)
        else {
            return;
        };
        let (id, name) = (p.id.clone(), p.name.clone());
        let input = self.name_input(&name, window, cx);
        let sub = cx.subscribe(&input, |this, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.confirm_rename_preset(cx);
            }
        });
        self._subs.push(sub);
        self.dialog = DialogState::Rename {
            id,
            input,
            error: false,
        };
        cx.notify();
    }

    pub fn open_delete_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_capture(cx);
        let Some(p) = self
            .current_preset()
            .filter(|p| p.group == PresetGroup::User)
        else {
            return;
        };
        self.dialog = DialogState::ConfirmDelete {
            id: p.id.clone(),
            name: p.name.clone(),
        };
        self.dialog_focus.focus(window, cx);
        cx.notify();
    }

    pub fn close_dialog(&mut self, cx: &mut Context<Self>) {
        self.dialog = DialogState::None;
        cx.notify();
    }

    fn reload_presets(&mut self) {
        self.user_presets = self.store.load_all();
        self.presets = presets::all_presets(&self.user_presets).into();
        // Preset bị xoá thì rời danh sách yêu thích; đổi tên thì menu khay cập nhật tên mới.
        self.prune_favorites();
        self.sync_tray_favorites();
        self.apply_hotkeys();
    }

    pub fn confirm_save_preset(&mut self, cx: &mut Context<Self>) {
        let DialogState::SavePreset { input, .. } = &self.dialog else {
            return;
        };
        let raw = input.read(cx).value().to_string();
        let Some(name) = presets::clean_name(&raw) else {
            if let DialogState::SavePreset { error, .. } = &mut self.dialog {
                *error = true;
            }
            cx.notify();
            return;
        };
        let taken: Vec<String> = self.user_presets.iter().map(|p| p.id.clone()).collect();
        let id = self.store.fresh_id(&name, &taken);
        let up = UserPreset {
            id: id.clone(),
            name,
            params: presets::voice_part(&self.voice),
        };
        match self.store.save(&up) {
            Ok(()) => {
                self.reload_presets();
                self.settings.preset_id = id;
                self.save_soon();
                self.dialog = DialogState::None;
            }
            Err(e) => {
                log::warn!("không lưu được preset: {e}");
                self.dialog = DialogState::None;
                self.push_notice(NoticeKind::Error, texts::preset_io_error(&e));
            }
        }
        cx.notify();
    }

    pub fn confirm_rename_preset(&mut self, cx: &mut Context<Self>) {
        let DialogState::Rename { id, input, .. } = &self.dialog else {
            return;
        };
        let id = id.clone();
        let raw = input.read(cx).value().to_string();
        let Some(name) = presets::clean_name(&raw) else {
            if let DialogState::Rename { error, .. } = &mut self.dialog {
                *error = true;
            }
            cx.notify();
            return;
        };
        if let Some(mut up) = self.user_presets.iter().find(|p| p.id == id).cloned() {
            up.name = name;
            if let Err(e) = self.store.save(&up) {
                log::warn!("không đổi tên được preset: {e}");
                self.push_notice(NoticeKind::Error, texts::preset_io_error(&e));
            }
            self.reload_presets();
        }
        self.dialog = DialogState::None;
        cx.notify();
    }

    pub fn confirm_delete_preset(&mut self, cx: &mut Context<Self>) {
        let DialogState::ConfirmDelete { id, .. } = &self.dialog else {
            return;
        };
        let id = id.clone();
        if let Err(e) = self.store.delete(&id) {
            log::warn!("không xoá được preset: {e}");
            self.push_notice(NoticeKind::Error, texts::preset_io_error(&e));
        }
        self.reload_presets();
        self.dialog = DialogState::None;
        // Đang chọn preset vừa xoá → về "Giọng gốc", giữ nguyên giọng đang chỉnh.
        if self.settings.preset_id == id {
            self.settings.preset_id = crate::settings::DEFAULT_PRESET.to_owned();
        }
        self.save_soon();
        cx.notify();
    }

    // ---- cửa sổ ẩn/hiện, khay, thoát ------------------------------------------------------

    /// Nút X (hoặc Alt+F4). Trả `true` = cho đóng thật (rồi app thoát), `false` = giữ cửa sổ.
    /// GPUI không giữ app sống khi không còn cửa sổ nào (và `TimbreApp` sống trong cửa sổ), nên
    /// "đóng" = ẩn cửa sổ đi chứ không huỷ nó: engine, timer, khay đều chạy tiếp.
    fn on_close_requested(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.quitting || self.settings.close_to_exit || self.tray.is_none() {
            // Không có khay thì ẩn đi là mất đường mở lại: đóng thật.
            self.prepare_to_quit(cx);
            return true;
        }
        self.end_capture(cx);
        if self.settings.tray_hint_shown {
            self.hide_window(cx);
        } else {
            self.dialog = DialogState::TrayHint;
            self.dialog_focus.focus(window, cx);
            cx.notify();
        }
        false
    }

    /// Windows: ẩn bằng platform (GPUI chưa có). macOS/khác: ẩn cả app qua GPUI.
    fn hide_window(&mut self, cx: &mut Context<Self>) {
        self.end_capture(cx);
        if !main_window::hide() {
            cx.hide();
        }
        self.hidden = true;
    }

    pub fn show_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !main_window::show() {
            cx.activate(true);
        }
        window.activate_window();
        self.hidden = false;
        cx.notify();
    }

    /// Trước khi thoát thật: lưu nốt thay đổi còn chờ (lưu trễ 600 ms), dừng engine, gỡ khay và
    /// phím tắt để không sót icon ma / phím bị giữ nếu entity không kịp drop.
    fn prepare_to_quit(&mut self, cx: &mut Context<Self>) {
        self.quitting = true;
        self.save_now(cx);
        self.session = None;
        self.tray = None;
        self.hotkeys = None;
    }

    /// Thoát thật: menu khay > Thoát.
    pub fn quit_app(&mut self, cx: &mut Context<Self>) {
        self.prepare_to_quit(cx);
        cx.quit();
    }

    /// Bấm "Ẩn xuống khay" ở hộp thoại lần đầu.
    pub fn confirm_tray_hint(&mut self, cx: &mut Context<Self>) {
        self.settings.tray_hint_shown = true;
        self.save_soon();
        self.dialog = DialogState::None;
        self.hide_window(cx);
        cx.notify();
    }

    pub fn set_close_to_exit(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.close_to_exit = on;
        self.save_soon();
        cx.notify();
    }

    pub fn set_auto_voice(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.auto_voice_on_start = on;
        self.save_soon();
        cx.notify();
    }

    /// Có hiện tuỳ chọn "Khởi động cùng Windows" không (demo giả lập để chụp màn hình).
    pub fn autostart_supported(&self) -> bool {
        autostart::supported() || self.demo
    }

    fn write_autostart(&mut self, on: bool) -> bool {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        match autostart::set_enabled(on, &exe, "--background") {
            Ok(()) => true,
            Err(e) => {
                log::warn!("không đổi được khởi động cùng máy: {e}");
                false
            }
        }
    }

    pub fn set_autostart(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.demo || self.write_autostart(on) {
            self.autostart_on = on;
        } else {
            self.push_notice(NoticeKind::Error, texts::t().autostart_failed.to_owned());
        }
        cx.notify();
    }

    // ---- preset yêu thích ----------------------------------------------------------------

    pub fn favorite_rank(&self, id: &str) -> Option<usize> {
        self.settings
            .favorites
            .iter()
            .position(|f| f == id)
            .map(|i| i + 1)
    }

    pub fn toggle_favorite(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(i) = self.settings.favorites.iter().position(|f| f == id) {
            self.settings.favorites.remove(i);
        } else if self.settings.favorites.len() >= MAX_FAVORITES {
            self.push_notice(NoticeKind::Error, texts::t().fav_full.to_owned());
        } else {
            self.settings.favorites.push(id.to_owned());
        }
        self.favorites_changed();
        cx.notify();
    }

    /// Bỏ id không còn tồn tại (preset đã xoá).
    fn prune_favorites(&mut self) {
        let presets = &self.presets;
        let before = self.settings.favorites.len();
        self.settings
            .favorites
            .retain(|id| presets.iter().any(|p| &p.id == id));
        if self.settings.favorites.len() != before {
            self.save_soon();
        }
    }

    fn favorites_changed(&mut self) {
        self.save_soon();
        self.sync_tray_favorites();
        self.apply_hotkeys();
    }

    fn sync_tray_favorites(&mut self) {
        let names: Vec<String> = self
            .settings
            .favorites
            .iter()
            .filter_map(|id| self.presets.iter().find(|p| &p.id == id))
            .map(texts::preset_name)
            .collect();
        if let Some(t) = &mut self.tray {
            t.set_favorites(&names);
        }
    }

    // ---- phím tắt ------------------------------------------------------------------------

    pub fn hotkeys_supported(&self) -> bool {
        self.hotkeys.is_some() || self.demo
    }

    /// Chuỗi hiện trong ô phím tắt ("" = chưa gán).
    pub fn hotkey_text(&self, slot: HotkeySlot) -> String {
        let h = &self.settings.hotkeys;
        match slot {
            HotkeySlot::ToggleVoice => h.toggle_voice.clone(),
            HotkeySlot::ToggleBypass => h.toggle_bypass.clone(),
            HotkeySlot::Favorites if h.favorite_mods.is_empty() => String::new(),
            HotkeySlot::Favorites => texts::hotkey_favorites_value(&h.favorite_mods),
            HotkeySlot::StopAll => h.stop_all.clone(),
            HotkeySlot::Clip(id) => self
                .settings
                .soundboard
                .clips
                .iter()
                .find(|c| c.id == id)
                .map_or_else(String::new, |c| c.hotkey.clone()),
        }
    }

    /// Cảnh báo (trùng, thiếu phím bổ trợ…) đang hiện cạnh ô phím tắt này.
    pub fn hotkey_warning(&self, slot: HotkeySlot) -> Option<&'static str> {
        self.hotkey_warn.get(&slot).copied()
    }

    /// Đăng ký lại toàn bộ phím tắt theo cài đặt; lỗi/trùng ghi vào `hotkey_warn` để UI cảnh báo.
    fn apply_hotkeys(&mut self) {
        let Some(h) = &mut self.hotkeys else { return };
        self.hotkey_warn.clear();
        if self.capturing.is_some() {
            // Đang ghi tổ hợp mới: gỡ hết để OS không nuốt phím.
            h.set(&[]);
            return;
        }
        let cfg = &self.settings.hotkeys;
        let mut bindings: Vec<(usize, Chord)> = Vec::new();
        if let Some(c) = cfg.toggle_voice_chord() {
            bindings.push((TAG_TOGGLE_VOICE, c));
        }
        if let Some(c) = cfg.toggle_bypass_chord() {
            bindings.push((TAG_TOGGLE_BYPASS, c));
        }
        // Chỉ chiếm Ctrl+Alt+n khi đã có preset yêu thích thứ n.
        for n in 0..self.settings.favorites.len() {
            if let Some(c) = u8::try_from(n + 1).ok().and_then(|k| cfg.favorite_chord(k)) {
                bindings.push((TAG_FAVORITE_BASE + n, c));
            }
        }
        if let Some(c) = cfg.stop_all_chord() {
            bindings.push((TAG_STOP_ALL, c));
        }
        for clip in &self.settings.soundboard.clips {
            if let Some(c) = Chord::parse(&clip.hotkey) {
                bindings.push((TAG_CLIP_BASE + clip.id as usize, c));
            }
        }
        // Tổ hợp trùng nhau: ô vừa sửa đăng ký sau cùng nên nó mới là ô bị cảnh báo.
        let edited = self.last_edited;
        bindings.sort_by_key(|(tag, _)| Some(slot_of_tag(*tag)) == edited);
        for (tag, result) in h.set(&bindings) {
            if result.is_err() {
                self.hotkey_warn
                    .insert(slot_of_tag(tag), texts::t().hotkey_in_use);
            }
        }
    }

    pub fn start_capture(&mut self, slot: HotkeySlot, window: &mut Window, cx: &mut Context<Self>) {
        self.capturing = Some(slot);
        self.hotkey_warn.remove(&slot);
        self.apply_hotkeys();
        self.capture_focus.focus(window, cx);
        cx.notify();
    }

    fn stop_capture(&mut self, cx: &mut Context<Self>) {
        self.capturing = None;
        self.apply_hotkeys();
        cx.notify();
    }

    /// Kết thúc việc ghi tổ hợp nếu đang ghi (đổi tab, mở dialog, ẩn cửa sổ): nếu không, phím tắt
    /// toàn cục vẫn đang bị gỡ và phím kế tiếp bị hiểu nhầm là tổ hợp mới.
    fn end_capture(&mut self, cx: &mut Context<Self>) {
        if self.capturing.is_some() {
            self.stop_capture(cx);
        }
    }

    pub fn clear_hotkey(&mut self, slot: HotkeySlot, cx: &mut Context<Self>) {
        let h = &mut self.settings.hotkeys;
        match slot {
            HotkeySlot::ToggleVoice => h.toggle_voice.clear(),
            HotkeySlot::ToggleBypass => h.toggle_bypass.clear(),
            HotkeySlot::Favorites => h.favorite_mods.clear(),
            HotkeySlot::StopAll => h.stop_all.clear(),
            HotkeySlot::Clip(id) => {
                if let Some(c) = self
                    .settings
                    .soundboard
                    .clips
                    .iter_mut()
                    .find(|c| c.id == id)
                {
                    c.hotkey.clear();
                }
            }
        }
        self.save_soon();
        self.apply_hotkeys();
        cx.notify();
    }

    /// Phím bấm khi đang ghi tổ hợp. Esc huỷ; thiếu phím bổ trợ thì nhắc và chờ tiếp.
    pub fn on_capture_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(slot) = self.capturing else { return };
        if ev.keystroke.key == "escape" {
            self.stop_capture(cx);
            return;
        }
        // Phím bổ trợ đứng một mình (hoặc phím lạ) không tạo được tổ hợp: chờ tiếp.
        let Some(key) = Key::from_name(&ev.keystroke.key) else {
            return;
        };
        let m = &ev.keystroke.modifiers;
        let mods = Mods {
            ctrl: m.control,
            alt: m.alt,
            shift: m.shift,
            meta: m.platform,
        };
        let Some(chord) = Chord::new(mods, key) else {
            self.hotkey_warn.insert(slot, texts::t().hotkey_needs_mod);
            cx.notify();
            return;
        };
        let h = &mut self.settings.hotkeys;
        match slot {
            HotkeySlot::ToggleVoice => h.toggle_voice = chord.to_string(),
            HotkeySlot::ToggleBypass => h.toggle_bypass = chord.to_string(),
            HotkeySlot::StopAll => h.stop_all = chord.to_string(),
            HotkeySlot::Clip(id) => {
                if let Some(c) = self
                    .settings
                    .soundboard
                    .clips
                    .iter_mut()
                    .find(|c| c.id == id)
                {
                    c.hotkey = chord.to_string();
                }
            }
            HotkeySlot::Favorites => {
                if !matches!(key, Key::Digit(1..=9)) {
                    self.hotkey_warn.insert(slot, texts::t().hotkey_needs_digit);
                    cx.notify();
                    return;
                }
                h.favorite_mods = mods.to_string();
            }
        }
        self.last_edited = Some(slot);
        self.save_soon();
        self.stop_capture(cx);
    }

    // ---- nhịp poll -----------------------------------------------------------------------

    fn start_timer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let mut wait = TICK_IDLE;
            loop {
                cx.background_executor().timer(wait).await;
                let Ok(next) = this.update_in(cx, |this, window, cx| this.tick(window, cx)) else {
                    break;
                };
                wait = next;
            }
        })
        .detach();
    }

    /// Việc từ khay, phím tắt và phiên thứ hai.
    fn poll_external(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut todo = Vec::new();
        if let Some(t) = &self.tray {
            for ev in t.poll() {
                todo.push(match ev {
                    TrayEvent::ToggleVoice => External::ToggleVoice,
                    TrayEvent::Favorite(n) => External::Favorite(n),
                    TrayEvent::Open => External::Open,
                    TrayEvent::Quit => External::Quit,
                });
            }
        }
        if let Some(h) = &self.hotkeys {
            for tag in h.poll() {
                todo.push(match tag {
                    TAG_TOGGLE_VOICE => External::ToggleVoice,
                    TAG_TOGGLE_BYPASS => External::ToggleBypass,
                    TAG_STOP_ALL => External::StopAll,
                    // Tag clip phải bắt trước nhánh yêu thích (nhánh "còn lại").
                    t if t >= TAG_CLIP_BASE => External::Clip((t - TAG_CLIP_BASE) as u32),
                    n => External::Favorite(n - TAG_FAVORITE_BASE),
                });
            }
        }
        if self
            .instance
            .as_ref()
            .is_some_and(instance::Guard::take_show_request)
        {
            todo.push(External::Open);
        }
        for action in todo {
            match action {
                External::ToggleVoice => self.toggle_engine(cx),
                External::ToggleBypass => {
                    let on = !self.bypass;
                    self.set_bypass(on, cx);
                }
                External::StopAll => self.stop_all_clips(cx),
                External::Clip(id) => self.toggle_clip(id, cx),
                External::Favorite(n) => {
                    if let Some(id) = self.settings.favorites.get(n).cloned() {
                        self.select_preset(&id, window, cx);
                    }
                }
                External::Open => self.show_window(window, cx),
                External::Quit => self.quit_app(cx),
            }
        }
    }

    /// Một nhịp: nhận việc từ ngoài, gửi tham số, đọc số đo, lưu trễ. Trả về nhịp kế tiếp.
    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Duration {
        let now = Instant::now();
        let dt = now.saturating_duration_since(self.last_tick);
        self.last_tick = now;

        // macOS: mở lại không qua khay (Dock) thì cửa sổ đã hiện, đừng coi là còn ẩn.
        if self.hidden && window.is_window_active() {
            self.hidden = false;
            cx.notify();
        }
        if self.demo && crate::demo::scroll_to_bottom() {
            // Chỉ để chụp màn hình phần cuối của tab dài (Cài đặt, Làm rõ mic, Soundboard).
            self.scroll_settings.scroll_to_bottom();
            self.scroll_mic.scroll_to_bottom();
            self.scroll_soundboard.scroll_to_bottom();
            cx.notify();
        }
        self.poll_external(window, cx);
        if !self.demo
            && self.settings.auto_update_check
            && self.next_update_check.is_some_and(|t| now >= t)
        {
            self.spawn_update_check(false, cx);
        }
        if let Some(t) = &self.tray {
            t.set_voice_on(self.link.wanted());
        }
        if self.audition_due.is_some_and(|t| now >= t) {
            self.audition_due = None;
            self.restart_audition(cx);
        }
        if self.reap_playback() {
            cx.notify();
        }

        if self.session.is_some() {
            self.tick_running(dt, cx);
        } else if !self.demo
            && !(self.meter_in.is_settled(theme::METER_MIN_DB)
                && self.meter_out.is_settled(theme::METER_MIN_DB))
        {
            // Engine vừa tắt: để kim rơi hết rồi thôi vẽ.
            self.meter_in
                .update(theme::METER_MIN_DB, dt, theme::METER_MIN_DB);
            self.meter_out
                .update(theme::METER_MIN_DB, dt, theme::METER_MIN_DB);
            self.redraw(cx);
        }

        if !self.demo && self.link.due_probe(now) {
            self.spawn_probe(cx);
        }
        if self.save_due.is_some_and(|t| now >= t) {
            self.save_now(cx);
        }
        self.tick_cable(cx);
        self.tick_update(cx);
        if self.session.is_some() && !self.hidden {
            TICK_RUNNING
        } else if self.cable_job.is_some() || self.update_job.is_some() {
            TICK_CABLE
        } else {
            TICK_IDLE
        }
    }

    /// Vẽ lại, trừ khi cửa sổ đang ẩn.
    fn redraw(&self, cx: &mut Context<Self>) {
        if !self.hidden {
            cx.notify();
        }
    }

    /// Đọc tiến độ job cài mic ảo; xong thì bỏ job.
    fn tick_cable(&mut self, cx: &mut Context<Self>) {
        let Some(job) = &self.cable_job else { return };
        let (ui, finished) = job.poll();
        if finished {
            self.cable_job = None;
        }
        if ui != self.cable_ui {
            self.cable_ui = ui;
            cx.notify();
        }
    }

    /// Thu thử, clip soundboard đã xong, và cảnh báo lọc ồn Tốt quá tải: đọc từ session mỗi nhịp.
    fn poll_session_extras(&mut self, rate: u32, _cx: &mut Context<Self>) {
        use std::sync::atomic::Ordering::Relaxed;
        let Some(s) = &mut self.session else { return };
        if matches!(self.rec_ui, RecUi::Recording(_)) {
            if let Some(orig) = s.recorder.take() {
                self.render_cache = None;
                self.rec_ui = RecUi::Ready(orig, rate);
            } else if s.recorder.busy() {
                self.rec_ui = RecUi::Recording(s.recorder.progress());
            } else {
                self.rec_ui = RecUi::Idle;
            }
        }
        for id in s.take_finished() {
            self.clips_playing.remove(&id);
        }
        self.denoise_overloaded = self.settings.denoise_engine == DenoiseEngine::Strong
            && self
                .underrun
                .observe(Instant::now(), s.status.denoise_underruns.load(Relaxed));
    }

    fn tick_running(&mut self, dt: Duration, cx: &mut Context<Self>) {
        let merged = self.merged();
        let Some(s) = &mut self.session else { return };
        if self.params_dirty && s.send(ChainCommand::SetParams(merged)) {
            self.params_dirty = false;
        }
        let stats = s.engine.stats();
        if !stats.running || stats.error.is_some() {
            if let Some(e) = &stats.error {
                log::warn!("engine dừng: {e}");
            }
            // Người dùng vẫn đang BẬT: chờ thiết bị về rồi tự dựng lại (không báo lỗi đỏ).
            self.drop_runtime(cx);
            self.link.engine_lost(Instant::now());
            cx.notify();
            return;
        }

        self.meter_in
            .update(db_from_peak(stats.in_peak), dt, theme::METER_MIN_DB);
        self.meter_out
            .update(db_from_peak(stats.out_peak), dt, theme::METER_MIN_DB);
        self.no_signal = self.silence.observe(Instant::now(), stats.in_peak);

        let state = s.calibration.state();
        let progress = s.calibration.progress();
        let gains = s.calibration.gains_db();
        let cutoffs = (
            s.status.detected_cutoff_hz.load(),
            s.status.effective_cutoff_hz.load(),
        );
        match (&self.calib, state) {
            (CalibUi::Waiting(_) | CalibUi::Running(_), CalibrationState::Running) => {
                self.calib = CalibUi::Running(progress);
            }
            (CalibUi::Running(_), CalibrationState::Done) => {
                self.settings.mic.clear.eq_gains_db = gains.map(|g| g.clamp(-6.0, 6.0));
                self.calib = CalibUi::Done;
                self.params_dirty = true;
                self.save_soon();
            }
            (CalibUi::Running(_), CalibrationState::Failed) => self.calib = CalibUi::Failed,
            (CalibUi::Waiting(t), _) if t.elapsed() > CALIBRATE_START_TIMEOUT => {
                self.calib = CalibUi::Idle;
            }
            _ => {}
        }
        self.poll_session_extras(stats.input_rate, cx);
        self.cutoffs = cutoffs;
        self.stats = Some(stats);
        self.redraw(cx);
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::WindowAppearance;

    use super::{
        HotkeySlot, Scheme, TAG_CLIP_BASE, TAG_FAVORITE_BASE, TAG_STOP_ALL, TAG_TOGGLE_BYPASS,
        TAG_TOGGLE_VOICE, ThemePref, scheme_for, slot_of_tag,
    };

    #[test]
    fn hotkey_tags_map_to_their_own_slot() {
        assert_eq!(slot_of_tag(TAG_TOGGLE_VOICE), HotkeySlot::ToggleVoice);
        assert_eq!(slot_of_tag(TAG_TOGGLE_BYPASS), HotkeySlot::ToggleBypass);
        assert_eq!(slot_of_tag(TAG_STOP_ALL), HotkeySlot::StopAll);
        for n in 0..9 {
            assert_eq!(slot_of_tag(TAG_FAVORITE_BASE + n), HotkeySlot::Favorites);
        }
        // Báo trùng của clip không được rơi nhầm vào ô Yêu thích.
        assert_eq!(slot_of_tag(TAG_CLIP_BASE + 7), HotkeySlot::Clip(7));
        assert_eq!(slot_of_tag(TAG_CLIP_BASE), HotkeySlot::Clip(0));
        const { assert!(TAG_FAVORITE_BASE + 9 < TAG_CLIP_BASE) };
    }

    #[test]
    fn explicit_theme_ignores_the_system() {
        for sys in [WindowAppearance::Light, WindowAppearance::Dark] {
            assert_eq!(scheme_for(ThemePref::Light, sys), Scheme::Light);
            assert_eq!(scheme_for(ThemePref::Dark, sys), Scheme::Dark);
        }
    }

    #[test]
    fn system_theme_follows_the_window_appearance() {
        let s = |a| scheme_for(ThemePref::System, a);
        assert_eq!(s(WindowAppearance::Light), Scheme::Light);
        assert_eq!(s(WindowAppearance::VibrantLight), Scheme::Light);
        assert_eq!(s(WindowAppearance::Dark), Scheme::Dark);
        assert_eq!(s(WindowAppearance::VibrantDark), Scheme::Dark);
    }
}
