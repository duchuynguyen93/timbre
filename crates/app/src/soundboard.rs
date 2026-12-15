//! Soundboard: giải mã clip (wav/mp3/ogg/flac) về 48 kHz mono. Chạy ở luồng nền, thuần (không
//! GPUI, không cpal) nên test được. Phần phát/trộn nằm ở `bridge::mixer`.

use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use timbre_engine::ENGINE_RATE;
use timbre_engine::resample::MonoResampler;

/// Độ dài tối đa của một clip.
pub const MAX_CLIP_SECONDS: u32 = 30;

/// Đuôi file được nhận (so sánh không phân biệt hoa thường).
pub const EXTENSIONS: [&str; 6] = ["wav", "mp3", "ogg", "oga", "flac", "wave"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// Không còn file ở đường dẫn đã lưu.
    NotFound,
    /// Không đọc được file (quyền, ổ đĩa).
    Unreadable,
    /// Định dạng không hỗ trợ hoặc file hỏng.
    Unsupported,
    /// Có định dạng nhưng không có tiếng nào.
    Empty,
    /// Dài quá [`MAX_CLIP_SECONDS`].
    TooLong,
}

/// Trạng thái giải mã một clip (chỉ ở bộ nhớ, không lưu).
#[derive(Clone)]
pub enum ClipState {
    Loading,
    Ready(Arc<[f32]>),
    Failed(DecodeError),
}

/// Đuôi file có nằm trong danh sách hỗ trợ không.
pub fn supported_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Tên hiển thị mặc định: tên file bỏ đuôi.
pub fn default_name(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .map_or_else(|| "clip".to_owned(), str::to_owned)
}

/// Gộp khung xen kẽ `channels` kênh thành mono (trung bình), nối vào `out`.
pub fn downmix_into(interleaved: &[f32], channels: usize, out: &mut Vec<f32>) {
    let channels = channels.max(1);
    if channels == 1 {
        out.extend_from_slice(interleaved);
        return;
    }
    let inv = 1.0 / channels as f32;
    out.extend(
        interleaved
            .chunks_exact(channels)
            .map(|f| f.iter().sum::<f32>() * inv),
    );
}

/// Đổi mono `rate` → 48 kHz. Bỏ độ trễ đầu của bộ lọc và xả đuôi bằng số 0 để không mất cuối clip.
pub fn to_engine_rate(mono: &[f32], rate: u32) -> Result<Vec<f32>, DecodeError> {
    if rate == ENGINE_RATE {
        return Ok(mono.to_vec());
    }
    let mut r = MonoResampler::new(rate, ENGINE_RATE).map_err(|_err| DecodeError::Unsupported)?;
    let expect = (mono.len() as u64 * u64::from(ENGINE_RATE)).div_ceil(u64::from(rate)) as usize;
    let delay = r.delay_frames();
    let mut out = Vec::with_capacity(expect + delay + 2048);
    r.feed(mono, |c| out.extend_from_slice(c));
    // Số 0 đủ để đẩy hết đuôi ra khỏi bộ lọc (độ trễ + một khối).
    let flush = vec![
        0.0f32;
        (delay as u64 * u64::from(rate) / u64::from(ENGINE_RATE)) as usize
            + rate as usize / 100
            + 512
    ];
    r.feed(&flush, |c| out.extend_from_slice(c));
    let out: Vec<f32> = out.into_iter().skip(delay).take(expect).collect();
    Ok(out)
}

/// Giải mã `path` về mono 48 kHz. Dừng ngay khi vượt [`MAX_CLIP_SECONDS`].
pub fn decode_file(path: &Path) -> Result<Vec<f32>, DecodeError> {
    let file = File::open(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => DecodeError::NotFound,
        _ => DecodeError::Unreadable,
    })?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|_err| DecodeError::Unsupported)?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or(DecodeError::Unsupported)?;
    let track_id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or(DecodeError::Unsupported)?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|_err| DecodeError::Unsupported)?;

    let mut mono: Vec<f32> = Vec::new();
    let mut scratch: Vec<f32> = Vec::new();
    let mut rate = 0u32;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            // Một số định dạng báo "hết file" bằng lỗi IO (UnexpectedEof).
            Err(SymError::IoError(_)) => break,
            Err(_) => return Err(DecodeError::Unsupported),
        };
        if packet.track_id != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(buf) => {
                rate = buf.spec().rate();
                let channels = buf.spec().channels().count();
                buf.copy_to_vec_interleaved::<f32>(&mut scratch);
                downmix_into(&scratch, channels, &mut mono);
                if mono.len() as u64 > u64::from(rate) * u64::from(MAX_CLIP_SECONDS) {
                    return Err(DecodeError::TooLong);
                }
            }
            // Gói hỏng lẻ tẻ: bỏ qua, giữ phần giải mã được.
            Err(SymError::DecodeError(_)) => {}
            Err(_) => break,
        }
    }
    if mono.is_empty() || rate == 0 {
        return Err(DecodeError::Empty);
    }
    let mut out = to_engine_rate(&mono, rate)?;
    for s in &mut out {
        if !s.is_finite() {
            *s = 0.0;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WAV PCM 16-bit gói tay (đủ cho symphonia, không cần crate ghi WAV).
    fn wav_bytes(rate: u32, channels: u16, frames: &[Vec<i16>]) -> Vec<u8> {
        let data: Vec<u8> = frames
            .iter()
            .flat_map(|f| f.iter().flat_map(|s| s.to_le_bytes()))
            .collect();
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&channels.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&(rate * u32::from(channels) * 2).to_le_bytes());
        v.extend_from_slice(&(channels * 2).to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(data.len() as u32).to_le_bytes());
        v.extend_from_slice(&data);
        v
    }

    fn sine_frames(hz: f64, rate: u32, secs: f64, channels: usize) -> Vec<Vec<i16>> {
        (0..(f64::from(rate) * secs) as usize)
            .map(|i| {
                let s = ((2.0 * std::f64::consts::PI * hz * i as f64 / f64::from(rate)).sin()
                    * 16000.0) as i16;
                vec![s; channels]
            })
            .collect()
    }

    fn write(dir: &Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn decodes_stereo_wav_to_48k_mono_with_the_right_length() {
        let dir = tempfile::tempdir().unwrap();
        let p = write(
            dir.path(),
            "a.wav",
            &wav_bytes(44_100, 2, &sine_frames(1000.0, 44_100, 1.0, 2)),
        );
        let out = decode_file(&p).unwrap();
        assert_eq!(out.len(), 48_000);
        let peak = out[5_000..40_000]
            .iter()
            .fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((0.45..0.55).contains(&peak), "peak {peak}");
        // Đuôi không bị cắt cụt: gần cuối clip vẫn còn tín hiệu.
        let tail = out[47_000..47_900]
            .iter()
            .fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(tail > 0.3, "tail {tail}");
    }

    #[test]
    fn native_48k_is_passed_through() {
        let dir = tempfile::tempdir().unwrap();
        let p = write(
            dir.path(),
            "b.wav",
            &wav_bytes(48_000, 1, &sine_frames(440.0, 48_000, 0.5, 1)),
        );
        assert_eq!(decode_file(&p).unwrap().len(), 24_000);
    }

    #[test]
    fn missing_file_is_reported_as_not_found() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            decode_file(&dir.path().join("nope.wav")),
            Err(DecodeError::NotFound)
        );
    }

    #[test]
    fn garbage_is_unsupported_not_a_panic() {
        let dir = tempfile::tempdir().unwrap();
        let p = write(
            dir.path(),
            "c.mp3",
            b"this is definitely not audio at all......",
        );
        assert_eq!(decode_file(&p), Err(DecodeError::Unsupported));
    }

    #[test]
    fn longer_than_30_seconds_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        // 31 s ở 8 kHz mono: nhỏ nhưng vượt giới hạn.
        let frames: Vec<Vec<i16>> = (0..8_000 * 31).map(|_| vec![100i16]).collect();
        let p = write(dir.path(), "d.wav", &wav_bytes(8_000, 1, &frames));
        assert_eq!(decode_file(&p), Err(DecodeError::TooLong));
    }

    #[test]
    fn empty_wav_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let p = write(dir.path(), "e.wav", &wav_bytes(48_000, 1, &[]));
        assert!(matches!(
            decode_file(&p),
            Err(DecodeError::Empty | DecodeError::Unsupported)
        ));
    }

    #[test]
    fn downmix_averages_channels() {
        let mut out = Vec::new();
        downmix_into(&[1.0, 0.0, 0.5, 0.5, 9.0], 2, &mut out);
        assert_eq!(out, vec![0.5, 0.5]);
        out.clear();
        downmix_into(&[0.1, 0.2], 1, &mut out);
        assert_eq!(out, vec![0.1, 0.2]);
    }

    #[test]
    fn extension_check_ignores_case() {
        assert!(supported_extension(Path::new("/a/B.MP3")));
        assert!(supported_extension(Path::new("x.flac")));
        assert!(!supported_extension(Path::new("x.aac")));
        assert!(!supported_extension(Path::new("noext")));
        assert_eq!(default_name(Path::new("/a/Air Horn.mp3")), "Air Horn");
    }
}
