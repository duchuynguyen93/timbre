//! Tài nguyên nhúng: icon Lucide của app, rồi bundle mặc định của gpui-kit làm dự phòng.

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        const ICONS: &[(&str, &[u8])] = &[
            $((concat!("icons/", $name, ".svg"),
               include_bytes!(concat!("../assets/icons/", $name, ".svg")).as_slice())),*
        ];
    };
}

icons!(
    "audio-lines",
    "bluetooth",
    "check",
    "download",
    "ear",
    "external-link",
    "headphones",
    "info",
    "mic",
    "pencil",
    "plug",
    "power",
    "refresh-cw",
    "rotate-ccw",
    "save",
    "sliders-horizontal",
    "trash-2",
    "triangle-alert",
    "upload",
    "x",
);

/// Icon khay hệ thống (36 px, vẽ ở 18 pt trên màn Retina).
pub const TRAY_ICON_PNG: &[u8] = include_bytes!("../assets/icon/timbre-tray.png");

/// Font chính (Inter, OFL — xem assets/fonts/OFL-Inter.txt).
pub const FONTS: [(&str, &[u8]); 1] = [("Inter", include_bytes!("../assets/fonts/Inter.ttf"))];

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, data)) = ICONS.iter().find(|(p, _)| *p == path) {
            return Ok(Some(Cow::Borrowed(data)));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut out: Vec<SharedString> = ICONS
            .iter()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::from(*p))
            .collect();
        out.extend(gpui_kit::assets::Assets.list(path)?);
        Ok(out)
    }
}
