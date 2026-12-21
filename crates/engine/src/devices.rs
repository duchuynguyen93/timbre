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

/// True for virtual audio endpoints (VB-Audio Virtual Cable, BlackHole): "CABLE Output", "CABLE Input",
/// "CABLE In 16ch", anything from "VB-Audio". Case-insensitive.
pub fn is_virtual_device(name: &str) -> bool {
    let n = name.to_lowercase();
    [
        "cable output",
        "cable input",
        "cable in 16ch",
        "vb-audio",
        "blackhole",
    ]
    .iter()
    .any(|needle| n.contains(needle))
}

/// What [`choose`] decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Choice {
    /// The system default is a usable pick: open it through [`concrete_default`].
    Default,
    /// Open the listed device at this index.
    Index(usize),
}

/// Why [`choose`] found nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChooseError {
    NoDefault,
    /// `avoid_virtual` and only virtual devices exist.
    NoReal,
    NotFound,
}

/// Pure device choice over `(name, is_default)` pairs.
///
/// - `wanted = Some(name)`: that exact name, always (even if it is virtual). Missing -> `NotFound`.
/// - `wanted = None`, `avoid_virtual = false`: the system default, whatever it is.
/// - `wanted = None`, `avoid_virtual = true`: the system default unless it is virtual (or there is
///   none); then the first real device. Only virtual devices -> `NoReal`. Never a virtual one.
pub(crate) fn choose(
    list: &[(&str, bool)],
    wanted: Option<&str>,
    avoid_virtual: bool,
    default_exists: bool,
    default_is_virtual: bool,
) -> Result<Choice, ChooseError> {
    if let Some(name) = wanted {
        return list
            .iter()
            .position(|(n, _)| *n == name)
            .map(Choice::Index)
            .ok_or(ChooseError::NotFound);
    }
    if !avoid_virtual {
        return if default_exists {
            Ok(Choice::Default)
        } else {
            Err(ChooseError::NoDefault)
        };
    }
    if default_exists && !default_is_virtual {
        return Ok(Choice::Default);
    }
    list.iter()
        .position(|(n, _)| !is_virtual_device(n))
        .map(Choice::Index)
        .ok_or(ChooseError::NoReal)
}

/// How a device is picked when no name is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    /// Microphone: never silently a virtual one.
    Input,
    /// The processed voice goes here: the system default exactly as before.
    MainOutput,
    /// Headphones / listening: never a virtual one.
    Listen,
}

impl Role {
    pub(crate) fn dir(self) -> Direction {
        match self {
            Self::Input => Direction::Input,
            Self::MainOutput | Self::Listen => Direction::Output,
        }
    }

    fn avoid_virtual(self) -> bool {
        !matches!(self, Self::MainOutput)
    }
}

/// Finds a device by exact name, or the default one for `None` (see [`Role`]).
pub(crate) fn pick(role: Role, name: Option<&str>) -> Result<cpal::Device, EngineError> {
    let dir = role.dir();
    let host = cpal::default_host();
    let mut all = devices(&host, dir);
    let default = default_device(&host, dir);
    let default_name = default.as_ref().map(device_name);
    let default_id = default.as_ref().and_then(|d| d.id().ok());
    let list: Vec<(String, bool)> = all
        .iter()
        .map(|d| {
            (
                device_name(d),
                default_id.is_some() && d.id().ok() == default_id,
            )
        })
        .collect();
    let view: Vec<(&str, bool)> = list.iter().map(|(n, d)| (n.as_str(), *d)).collect();
    let chosen = choose(
        &view,
        name,
        role.avoid_virtual(),
        default.is_some(),
        default_name.as_deref().is_some_and(is_virtual_device),
    );
    match chosen {
        Ok(Choice::Default) => {
            concrete_default(&host, dir).ok_or_else(|| EngineError::NoDefaultDevice(dir.label()))
        }
        Ok(Choice::Index(i)) => Ok(all.swap_remove(i)),
        Err(ChooseError::NotFound) => Err(EngineError::DeviceNotFound {
            kind: dir.label(),
            name: name.unwrap_or_default().to_owned(),
        }),
        Err(ChooseError::NoDefault) => Err(EngineError::NoDefaultDevice(dir.label())),
        Err(ChooseError::NoReal) => Err(match dir {
            Direction::Input => EngineError::NoRealInput,
            Direction::Output => EngineError::NoRealOutput,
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

    const CABLE_OUT: &str = "CABLE Output (VB-Audio Virtual Cable)";
    const CABLE_IN: &str = "CABLE Input (VB-Audio Virtual Cable)";

    fn pick_input(list: &[(&str, bool)], wanted: Option<&str>) -> Result<Choice, ChooseError> {
        let default = list.iter().find(|(_, d)| *d);
        choose(
            list,
            wanted,
            true,
            default.is_some(),
            default.is_some_and(|(n, _)| is_virtual_device(n)),
        )
    }

    #[test]
    fn virtual_names_are_recognised() {
        for n in [
            CABLE_OUT,
            CABLE_IN,
            "CABLE In 16ch (VB-Audio Virtual Cable)",
            "VB-Audio Point",
            "BlackHole 2ch",
            "cable output",
        ] {
            assert!(is_virtual_device(n), "{n}");
        }
        for n in ["Microphone (USB Audio)", "Speakers (Realtek Audio)", ""] {
            assert!(!is_virtual_device(n), "{n}");
        }
    }

    #[test]
    fn default_real_mic_is_kept() {
        let list = [("USB Mic", true), (CABLE_OUT, false)];
        assert_eq!(pick_input(&list, None), Ok(Choice::Default));
    }

    #[test]
    fn default_virtual_mic_falls_to_first_real_mic() {
        let list = [(CABLE_OUT, true), ("USB Mic", false), ("Webcam", false)];
        assert_eq!(pick_input(&list, None), Ok(Choice::Index(1)));
    }

    #[test]
    fn only_virtual_mics_is_an_error_not_a_silent_capture() {
        let list = [(CABLE_OUT, true), ("BlackHole 2ch", false)];
        assert_eq!(pick_input(&list, None), Err(ChooseError::NoReal));
        assert_eq!(pick_input(&[], None), Err(ChooseError::NoReal));
    }

    #[test]
    fn explicit_name_is_always_respected() {
        let list = [("USB Mic", true), (CABLE_OUT, false)];
        assert_eq!(pick_input(&list, Some(CABLE_OUT)), Ok(Choice::Index(1)));
        assert_eq!(pick_input(&list, Some("Gone")), Err(ChooseError::NotFound));
    }

    #[test]
    fn no_default_but_a_real_mic_exists() {
        let list = [("USB Mic", false)];
        assert_eq!(pick_input(&list, None), Ok(Choice::Index(0)));
    }

    #[test]
    fn listening_skips_a_virtual_default_output() {
        let list = [(CABLE_IN, true), ("Headphones", false)];
        assert_eq!(pick_input(&list, None), Ok(Choice::Index(1)));
        let only = [(CABLE_IN, true)];
        assert_eq!(pick_input(&only, None), Err(ChooseError::NoReal));
    }

    #[test]
    fn main_output_keeps_the_system_default() {
        // avoid_virtual = false: exactly today's behaviour, even if the default is virtual.
        let list = [(CABLE_IN, true), ("Speakers", false)];
        assert_eq!(choose(&list, None, false, true, true), Ok(Choice::Default));
        assert_eq!(
            choose(&[], None, false, false, false),
            Err(ChooseError::NoDefault)
        );
    }
}
