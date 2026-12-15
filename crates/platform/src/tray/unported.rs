//! Bản đứng thế cho OS chưa hỗ trợ khay hệ thống.

use super::{TrayError, TrayEvent, TrayLabels};

pub struct Tray;

impl Tray {
    pub fn new(_icon_png: &[u8], _labels: &TrayLabels) -> Result<Self, TrayError> {
        Err(TrayError::Unsupported)
    }

    pub fn set_labels(&self, _labels: &TrayLabels) {}

    pub fn set_voice_on(&self, _on: bool) {}

    pub fn set_favorites(&mut self, _names: &[String]) {}

    pub fn poll(&self) -> Vec<TrayEvent> {
        Vec::new()
    }
}
