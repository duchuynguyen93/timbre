//! Bản thật (Windows/macOS) trên `tray-icon`.

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, Submenu};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use super::{MAX_FAVORITES, TrayError, TrayEvent, TrayLabels};

const ID_VOICE: &str = "voice";
const ID_OPEN: &str = "open";
const ID_QUIT: &str = "quit";
const ID_FAV_PREFIX: &str = "fav-";

pub struct Tray {
    icon: TrayIcon,
    voice: CheckMenuItem,
    favorites: Submenu,
    open: MenuItem,
    quit: MenuItem,
    /// Mục mờ "chưa có yêu thích", chỉ nằm trong submenu khi danh sách rỗng.
    empty_hint: MenuItem,
    fav_items: Vec<MenuItem>,
}

/// Giải mã PNG RGBA 8 bit (icon khay nhúng sẵn trong app).
fn decode_png(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or("ảnh quá lớn")?];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        other => return Err(format!("kiểu ảnh {other:?} chưa hỗ trợ")),
    };
    Ok((rgba, info.width, info.height))
}

fn make_icon(png_bytes: &[u8]) -> Result<Icon, TrayError> {
    // Windows: icon id 1 nhúng trong exe (build.rs) có đủ cỡ, sắc nét hơn ảnh co từ PNG.
    #[cfg(windows)]
    if let Ok(icon) = Icon::from_resource(1, None) {
        return Ok(icon);
    }
    let (rgba, w, h) = decode_png(png_bytes).map_err(TrayError::Create)?;
    // 2.0: ảnh 36 px vẽ ở 18 pt, nét trên màn Retina (macOS); Windows bỏ qua hệ số này.
    Icon::from_rgba_with_scale(rgba, w, h, 2.0).map_err(|e| TrayError::Create(e.to_string()))
}

impl Tray {
    /// Tạo icon + menu. Gọi trên luồng chính.
    pub fn new(icon_png: &[u8], labels: &TrayLabels) -> Result<Self, TrayError> {
        let err = |e: tray_icon::menu::Error| TrayError::Create(e.to_string());
        let voice = CheckMenuItem::with_id(ID_VOICE, &labels.voice_toggle, true, false, None);
        let favorites = Submenu::new(&labels.favorites, true);
        let empty_hint = MenuItem::new(&labels.no_favorites, false, None);
        favorites.append(&empty_hint).map_err(err)?;
        let open = MenuItem::with_id(ID_OPEN, &labels.open, true, None);
        let quit = MenuItem::with_id(ID_QUIT, &labels.quit, true, None);

        let menu = Menu::new();
        menu.append(&voice).map_err(err)?;
        menu.append(&favorites).map_err(err)?;
        menu.append(&tray_icon::menu::PredefinedMenuItem::separator())
            .map_err(err)?;
        menu.append(&open).map_err(err)?;
        menu.append(&quit).map_err(err)?;

        let icon = TrayIconBuilder::new()
            .with_icon(make_icon(icon_png)?)
            .with_tooltip(&labels.tooltip)
            .with_menu(Box::new(menu))
            // Bấm trái = mở cửa sổ; menu ở bấm phải.
            .with_menu_on_left_click(false)
            .build()
            .map_err(|e| TrayError::Create(e.to_string()))?;
        Ok(Self {
            icon,
            voice,
            favorites,
            open,
            quit,
            empty_hint,
            fav_items: Vec::new(),
        })
    }

    /// Đổi chữ của menu và tooltip (đổi ngôn ngữ khi app đang chạy).
    pub fn set_labels(&self, labels: &TrayLabels) {
        self.voice.set_text(&labels.voice_toggle);
        self.favorites.set_text(&labels.favorites);
        self.empty_hint.set_text(&labels.no_favorites);
        self.open.set_text(&labels.open);
        self.quit.set_text(&labels.quit);
        let _ = self.icon.set_tooltip(Some(&labels.tooltip));
    }

    /// Đồng bộ dấu tick "Đổi giọng" (bấm vào mục này tự đảo tick, app đặt lại theo trạng thái thật).
    pub fn set_voice_on(&self, on: bool) {
        if self.voice.is_checked() != on {
            self.voice.set_checked(on);
        }
    }

    /// Thay danh sách yêu thích trong submenu (tối đa [`MAX_FAVORITES`]).
    pub fn set_favorites(&mut self, names: &[String]) {
        for item in self.fav_items.drain(..) {
            let _ = self.favorites.remove(&item);
        }
        let _ = self.favorites.remove(&self.empty_hint);
        if names.is_empty() {
            let _ = self.favorites.append(&self.empty_hint);
            return;
        }
        for (i, name) in names.iter().take(MAX_FAVORITES).enumerate() {
            let item = MenuItem::with_id(
                format!("{ID_FAV_PREFIX}{i}"),
                format!("{}. {name}", i + 1),
                true,
                None,
            );
            if self.favorites.append(&item).is_ok() {
                self.fav_items.push(item);
            }
        }
    }

    /// Sự kiện menu/icon từ lần poll trước.
    pub fn poll(&self) -> Vec<TrayEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            let id = ev.id.0.as_str();
            match id {
                ID_VOICE => out.push(TrayEvent::ToggleVoice),
                ID_OPEN => out.push(TrayEvent::Open),
                ID_QUIT => out.push(TrayEvent::Quit),
                _ => {
                    if let Some(n) = id.strip_prefix(ID_FAV_PREFIX).and_then(|n| n.parse().ok()) {
                        out.push(TrayEvent::Favorite(n));
                    }
                }
            }
        }
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                out.push(TrayEvent::Open);
            }
        }
        out
    }
}
