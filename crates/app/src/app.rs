//! Trạng thái và logic của app. `render` (view.rs) chỉ vẽ lại từ đây; mọi thay đổi đi qua
//! các method ở đây và gọi `cx.notify()`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::slider::{SliderEvent, SliderState};
use gpui_kit::*;
use timbre_dsp::{
    BandSource, CalibrationState, ChainCommand, ChainParams, LatencyMode, Preset, PresetGroup,
    UserPreset,
};
use timbre_engine::{
    DeviceInfo, EngineConfig, EngineStats, find_virtual_cable, list_inputs, list_outputs,
};
use timbre_ui::{db_from_peak, theme};

use crate::bridge::Session;
use crate::cable_install::{CableFail, CableJob, CableUi};
use crate::files;
use crate::knobs::{self, Knob};
use crate::meters::MeterState;
use crate::presets::{self, UserStore};
use crate::settings::{MicSettings, Settings};
use crate::texts;

/// Nhịp poll khi engine chạy (~30 lần/s).
const TICK_RUNNING: Duration = Duration::from_millis(33);
/// Nhịp khi rảnh: chỉ để xử lý lưu trễ; không vẽ lại.
const TICK_IDLE: Duration = Duration::from_millis(250);
/// Lưu cài đặt sau chừng này im lặng kể từ lần chỉnh cuối.
const SAVE_DELAY: Duration = Duration::from_millis(600);
/// Thời gian chờ chuỗi DSP nhận lệnh hiệu chỉnh trước khi bỏ cuộc.
const CALIBRATE_START_TIMEOUT: Duration = Duration::from_secs(2);
/// Nhịp khi đang tải/mở bộ cài mic ảo (đủ mượt cho thanh tiến độ).
const TICK_CABLE: Duration = Duration::from_millis(100);
pub const CALIBRATE_SECONDS: f32 = 5.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Voice,
    Mic,
    Devices,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Voice, Tab::Mic, Tab::Devices];

    pub fn from_env(s: &str) -> Option<Self> {
        match s {
            "voice" => Some(Self::Voice),
            "mic" => Some(Self::Mic),
            "devices" => Some(Self::Devices),
            _ => None,
        }
    }
}

/// Thông báo lỗi hiện ở banner đỏ dưới thanh trên cùng.
pub struct Notice {
    pub text: String,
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
    pub notice: Option<Notice>,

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

    pub sliders: Vec<(Knob, Entity<SliderState>)>,
    pub scroll_voice: ScrollHandle,
    pub scroll_mic: ScrollHandle,
    pub scroll_devices: ScrollHandle,
    pub scroll_presets: ScrollHandle,
    _subs: Vec<Subscription>,
}

impl TimbreApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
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
            bypass: false,
            demo: crate::demo::enabled(),
            stats: None,
            cutoffs: (0.0, 0.0),
            meter_in: MeterState::new(theme::METER_MIN_DB),
            meter_out: MeterState::new(theme::METER_MIN_DB),
            last_tick: Instant::now(),
            params_dirty: false,
            save_due: None,
            notice: None,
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
            sliders: Vec::new(),
            scroll_voice: ScrollHandle::new(),
            scroll_mic: ScrollHandle::new(),
            scroll_devices: ScrollHandle::new(),
            scroll_presets: ScrollHandle::new(),
            _subs: Vec::new(),
        };

        if this.demo {
            crate::demo::apply_settings(&mut this);
            if let Some(ui) = crate::demo::cable_mode() {
                this.cable_demo = true;
                this.cable_ui = ui;
            }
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
        theme::tint_sliders(cx, this.tab_tint());
        if this.demo {
            this.stats = Some(crate::demo::stats());
            this.cutoffs = (3_800.0, 3_800.0);
            this.meter_in.level_db = -21.0;
            this.meter_in.hold_db = -9.0;
            this.meter_out.level_db = -15.0;
            this.meter_out.hold_db = -5.0;
        }
        this.refresh_devices(cx);
        this.start_timer(cx);
        this
    }

    // ---- truy vấn thuần ------------------------------------------------------------------

    /// Tham số thực gửi xuống chuỗi.
    pub fn merged(&self) -> ChainParams {
        presets::merge(&self.voice, &self.settings.mic)
    }

    pub fn running(&self) -> bool {
        self.session.is_some() || self.demo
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

    /// Núm này đã khác preset gốc chưa (chỉ với núm giọng).
    pub fn knob_modified(&self, knob: Knob) -> bool {
        !knob.is_mic()
            && self
                .current_preset()
                .is_some_and(|p| knob.get(&self.voice) != knob.get(&p.params))
    }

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

    /// Tên đầu ra thực sự dùng: lựa chọn của người dùng, hoặc cáp ảo nếu thấy.
    pub fn effective_output(&self) -> Option<String> {
        self.settings
            .output
            .clone()
            .or_else(|| find_virtual_cable(&self.outputs).map(|d| d.name.clone()))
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
    }

    fn save_now(&mut self, cx: &mut Context<Self>) {
        self.save_due = None;
        if self.demo {
            return;
        }
        self.settings.voice = self.voice;
        if let Err(e) = self.settings.save(&self.settings_path) {
            log::warn!("không lưu được settings.json: {e}");
            self.notice = Some(Notice {
                text: texts::SETTINGS_SAVE_FAILED.to_owned(),
            });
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

    pub fn dismiss_notice(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        cx.notify();
    }

    pub fn dismiss_cable_banner(&mut self, cx: &mut Context<Self>) {
        self.settings.cable_banner_dismissed = true;
        self.save_soon();
        cx.notify();
    }

    /// Bấm "Cài mic ảo": tải + kiểm + mở bộ cài gốc của VB-Audio trên thread nền.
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

    pub fn toggle_engine(&mut self, cx: &mut Context<Self>) {
        if self.demo {
            return;
        }
        if self.session.is_some() {
            self.stop_engine();
        } else {
            self.start_engine();
        }
        cx.notify();
    }

    fn restart_if_running(&mut self, cx: &mut Context<Self>) {
        if self.session.is_some() {
            self.stop_engine();
            self.start_engine();
            cx.notify();
        }
    }

    fn stop_engine(&mut self) {
        self.session = None;
        self.stats = None;
        self.cutoffs = (0.0, 0.0);
        self.calib = CalibUi::Idle;
    }

    fn start_engine(&mut self) {
        self.notice = None;
        let config = EngineConfig {
            input: self.settings.input.clone(),
            output: self.effective_output(),
            monitor: self.settings.monitor.clone(),
            monitor_enabled: self.settings.monitor_enabled,
            ..EngineConfig::default()
        };
        match Session::start(
            config,
            self.settings.latency_mode,
            self.merged(),
            self.bypass,
        ) {
            Ok(s) => {
                self.session = Some(s);
                self.params_dirty = false;
                self.last_tick = Instant::now();
            }
            Err(e) => {
                log::warn!("không bật được engine: {e}");
                self.notice = Some(Notice {
                    text: texts::engine_error(&e),
                });
            }
        }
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
                .placeholder(texts::DLG_NAME_PLACEHOLDER)
                .default_value(initial)
        });
        input.update(cx, |i, cx| i.focus(window, cx));
        input
    }

    pub fn open_save_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
                self.notice = Some(Notice {
                    text: texts::preset_io_error(&e),
                });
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
                self.notice = Some(Notice {
                    text: texts::preset_io_error(&e),
                });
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
            self.notice = Some(Notice {
                text: texts::preset_io_error(&e),
            });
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

    // ---- nhịp poll -----------------------------------------------------------------------

    fn start_timer(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut wait = TICK_IDLE;
            loop {
                cx.background_executor().timer(wait).await;
                let Ok(next) = this.update(cx, |this, cx| this.tick(cx)) else {
                    break;
                };
                wait = next;
            }
        })
        .detach();
    }

    /// Một nhịp: gửi tham số, đọc số đo, lưu trễ. Trả về nhịp kế tiếp.
    fn tick(&mut self, cx: &mut Context<Self>) -> Duration {
        let now = Instant::now();
        let dt = now.saturating_duration_since(self.last_tick);
        self.last_tick = now;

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
            cx.notify();
        }

        if self.save_due.is_some_and(|t| now >= t) {
            self.save_now(cx);
        }
        self.tick_cable(cx);
        if self.session.is_some() {
            TICK_RUNNING
        } else if self.cable_job.is_some() {
            TICK_CABLE
        } else {
            TICK_IDLE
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
            self.stop_engine();
            self.notice = Some(Notice {
                text: texts::DEVICE_LOST.to_owned(),
            });
            cx.notify();
            return;
        }

        self.meter_in
            .update(db_from_peak(stats.in_peak), dt, theme::METER_MIN_DB);
        self.meter_out
            .update(db_from_peak(stats.out_peak), dt, theme::METER_MIN_DB);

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
        self.cutoffs = cutoffs;
        self.stats = Some(stats);
        cx.notify();
    }
}
