//! Device enumeration and the pure name/rate heuristics built on it.

use cpal::traits::{DeviceTrait, HostTrait};

use crate::error::EngineError;

/// One audio endpoint as the OS reports it (default configuration).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub name: String,
    pub default_rate: u32,
    pub channels: u16,
    pub is_default: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    Input,
    Output,
}

impl Direction {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Output => "output",
        }
    }
}

pub(crate) fn device_name(device: &cpal::Device) -> String {
    device
        .description()
        .map_or_else(|_| "<unknown device>".to_owned(), |d| d.name().to_owned())
}

fn default_device(host: &cpal::Host, dir: Direction) -> Option<cpal::Device> {
    match dir {
        Direction::Input => host.default_input_device(),
        Direction::Output => host.default_output_device(),
    }
}

fn devices(host: &cpal::Host, dir: Direction) -> Vec<cpal::Device> {
    let list = match dir {
        Direction::Input => host.input_devices().map(Iterator::collect),
        Direction::Output => host.output_devices().map(Iterator::collect),
    };
    list.unwrap_or_default()
}

pub(crate) fn default_config(
    device: &cpal::Device,
    dir: Direction,
) -> Result<cpal::SupportedStreamConfig, cpal::Error> {
    match dir {
        Direction::Input => device.default_input_config(),
        Direction::Output => device.default_output_config(),
    }
}

/// The default device resolved to the concrete endpoint it currently points at.
///
/// On WASAPI, cpal's default-device handle activates a "virtual default" audio client through
/// `ActivateAudioInterfaceAsync`, which fails on some machines ("Failed to build/initialize audio
/// client") where opening the same endpoint by its own handle works. Our own link state machine
/// already restarts on device changes, so the virtual handle's auto-rerouting isn't needed.
/// Falls back to the virtual handle when the endpoint can't be matched.
fn concrete_default(host: &cpal::Host, dir: Direction) -> Option<cpal::Device> {
    let default = default_device(host, dir)?;
    let Ok(id) = default.id() else {
        return Some(default);
    };
    Some(
        devices(host, dir)
            .into_iter()
            .find(|d| d.id().ok().as_ref() == Some(&id))
            .unwrap_or(default),
    )
}

/// Finds a device by exact name, or the default one for `None`.
pub(crate) fn pick(dir: Direction, name: Option<&str>) -> Result<cpal::Device, EngineError> {
    let host = cpal::default_host();
    match name {
        None => {
            concrete_default(&host, dir).ok_or_else(|| EngineError::NoDefaultDevice(dir.label()))
        }
        Some(wanted) => devices(&host, dir)
            .into_iter()
            .find(|d| device_name(d) == wanted)
            .ok_or_else(|| EngineError::DeviceNotFound {
                kind: dir.label(),
                name: wanted.to_owned(),
            }),
    }
}

fn list(dir: Direction) -> Vec<DeviceInfo> {
    let host = cpal::default_host();
    let default_id = default_device(&host, dir).and_then(|d| d.id().ok());
    devices(&host, dir)
        .into_iter()
        .filter_map(|d| {
            let cfg = default_config(&d, dir).ok()?;
            let is_default = default_id.is_some() && d.id().ok() == default_id;
            Some(DeviceInfo {
                name: device_name(&d),
                default_rate: cfg.sample_rate(),
                channels: cfg.channels(),
                is_default,
            })
        })
        .collect()
}

/// Capture devices that can be opened. Empty when the host reports an error.
pub fn list_inputs() -> Vec<DeviceInfo> {
    list(Direction::Input)
}

/// Playback devices that can be opened. Empty when the host reports an error.
pub fn list_outputs() -> Vec<DeviceInfo> {
    list(Direction::Output)
}

/// Picks the virtual audio cable to send the processed voice to: "CABLE Input" first, then any
/// "VB-Audio" device, then "BlackHole" (macOS). Case-insensitive.
pub fn find_virtual_cable(outputs: &[DeviceInfo]) -> Option<&DeviceInfo> {
    ["cable input", "vb-audio", "blackhole"]
        .iter()
        .find_map(|needle| {
            outputs
                .iter()
                .find(|d| d.name.to_lowercase().contains(needle))
        })
}

/// A Bluetooth headset mic in Hands-Free mode (8/16 kHz): the default rate is the reliable sign,
/// the name is a fallback. An unknown rate (0) is not taken as a sign.
pub fn looks_like_bluetooth_handsfree(d: &DeviceInfo) -> bool {
    let name = d.name.to_lowercase();
    (d.default_rate > 0 && d.default_rate <= 16_000)
        || name.contains("hands-free")
        || name.contains("handsfree")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(name: &str, rate: u32) -> DeviceInfo {
        DeviceInfo {
            name: name.to_owned(),
            default_rate: rate,
            channels: 2,
            is_default: false,
        }
    }

    #[test]
    fn cable_input_wins_over_other_vb_audio_devices() {
        let outs = [
            dev("Speakers (Realtek Audio)", 48_000),
            dev("CABLE In 16ch (VB-Audio Virtual Cable)", 48_000),
            dev("CABLE Input (VB-Audio Virtual Cable)", 48_000),
            dev("BlackHole 2ch", 48_000),
        ];
        assert_eq!(
            find_virtual_cable(&outs).unwrap().name,
            "CABLE Input (VB-Audio Virtual Cable)"
        );
    }

    #[test]
    fn falls_back_to_vb_audio_then_blackhole() {
        let outs = [dev("Speakers", 48_000), dev("VB-Audio Point", 48_000)];
        assert_eq!(find_virtual_cable(&outs).unwrap().name, "VB-Audio Point");
        let outs = [
            dev("MacBook Speakers", 48_000),
            dev("blackhole 16ch", 48_000),
        ];
        assert_eq!(find_virtual_cable(&outs).unwrap().name, "blackhole 16ch");
    }

    #[test]
    fn matching_ignores_case_and_none_when_absent() {
        let outs = [dev("cable input (vb-audio virtual cable)", 44_100)];
        assert!(find_virtual_cable(&outs).is_some());
        assert!(find_virtual_cable(&[dev("Speakers", 48_000)]).is_none());
        assert!(find_virtual_cable(&[]).is_none());
    }

    #[test]
    fn bluetooth_handsfree_by_rate_or_name() {
        assert!(looks_like_bluetooth_handsfree(&dev(
            "Headset Microphone",
            8_000
        )));
        assert!(looks_like_bluetooth_handsfree(&dev(
            "Headset Microphone",
            16_000
        )));
        assert!(looks_like_bluetooth_handsfree(&dev(
            "Headset (WH-1000XM4 Hands-Free)",
            48_000
        )));
        assert!(looks_like_bluetooth_handsfree(&dev(
            "Buds HandsFree AG Audio",
            44_100
        )));
        assert!(!looks_like_bluetooth_handsfree(&dev(
            "Microphone (USB)",
            48_000
        )));
        assert!(!looks_like_bluetooth_handsfree(&dev(
            "Corsair HS80 Mic",
            96_000
        )));
        assert!(!looks_like_bluetooth_handsfree(&dev("Unknown", 0)));
    }
}
