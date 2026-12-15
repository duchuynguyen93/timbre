//! Sample-format conversion and channel mixing. Pure functions, real-time safe.

/// A device sample type the engine can read from and write to.
pub trait Sample32: Copy + Send + 'static {
    fn to_f32(self) -> f32;
    fn from_f32(v: f32) -> Self;
}

impl Sample32 for f32 {
    #[inline]
    fn to_f32(self) -> f32 {
        self
    }
    #[inline]
    fn from_f32(v: f32) -> Self {
        // A NaN would be undefined behaviour for some drivers; clamp to the legal range too.
        if v.is_nan() { 0.0 } else { v.clamp(-1.0, 1.0) }
    }
}

impl Sample32 for i16 {
    #[inline]
    fn to_f32(self) -> f32 {
        f32::from(self) / 32768.0
    }
    #[inline]
    fn from_f32(v: f32) -> Self {
        if v.is_nan() {
            0
        } else {
            (v.clamp(-1.0, 1.0) * 32767.0).round() as Self
        }
    }
}

impl Sample32 for u16 {
    #[inline]
    fn to_f32(self) -> f32 {
        (f32::from(self) - 32768.0) / 32768.0
    }
    #[inline]
    fn from_f32(v: f32) -> Self {
        if v.is_nan() {
            32768
        } else {
            (v.clamp(-1.0, 1.0) * 32767.0 + 32768.0).round() as Self
        }
    }
}

/// Averages interleaved frames of `channels` into mono. Converts `min(frames, out.len())`
/// frames and returns how many were written. A trailing partial frame is ignored.
pub fn downmix_to_mono<T: Sample32>(input: &[T], channels: usize, out: &mut [f32]) -> usize {
    if channels == 0 {
        return 0;
    }
    if channels == 1 {
        let n = input.len().min(out.len());
        for (o, &s) in out[..n].iter_mut().zip(input) {
            *o = s.to_f32();
        }
        return n;
    }
    let inv = 1.0 / channels as f32;
    let mut n = 0;
    for (o, frame) in out.iter_mut().zip(input.chunks_exact(channels)) {
        let mut sum = 0.0;
        for &s in frame {
            sum += s.to_f32();
        }
        *o = sum * inv;
        n += 1;
    }
    n
}

/// Copies each mono sample to all `channels` of the interleaved `out`. Writes
/// `min(mono.len(), out.len() / channels)` frames and returns that count.
pub fn upmix_mono<T: Sample32>(mono: &[f32], channels: usize, out: &mut [T]) -> usize {
    if channels == 0 {
        return 0;
    }
    let mut n = 0;
    for (frame, &s) in out.chunks_exact_mut(channels).zip(mono) {
        frame.fill(T::from_f32(s));
        n += 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmix_averages_channels() {
        let stereo = [1.0f32, 0.0, 0.5, 0.5, -1.0, 1.0];
        let mut out = [9.0; 3];
        assert_eq!(downmix_to_mono(&stereo, 2, &mut out), 3);
        assert_eq!(out, [0.5, 0.5, 0.0]);
    }

    #[test]
    fn downmix_mono_passthrough_and_partial_frame() {
        let mut out = [0.0; 8];
        assert_eq!(downmix_to_mono(&[0.25f32, 0.5], 1, &mut out), 2);
        assert_eq!(&out[..2], &[0.25, 0.5]);
        // 5 samples of 2 channels = 2 whole frames.
        assert_eq!(downmix_to_mono(&[1.0f32; 5], 2, &mut out), 2);
    }

    #[test]
    fn downmix_respects_output_capacity() {
        let mut out = [0.0; 2];
        assert_eq!(downmix_to_mono(&[0.1f32; 12], 3, &mut out), 2);
    }

    #[test]
    fn upmix_duplicates_to_every_channel() {
        let mut out = [0.0f32; 8];
        assert_eq!(upmix_mono(&[0.1, 0.2], 4, &mut out), 2);
        assert_eq!(out, [0.1, 0.1, 0.1, 0.1, 0.2, 0.2, 0.2, 0.2]);
    }

    #[test]
    fn i16_conversion() {
        assert_eq!(0i16.to_f32(), 0.0);
        assert_eq!((-32768i16).to_f32(), -1.0);
        assert!((16384i16.to_f32() - 0.5).abs() < 1e-6);
        assert_eq!(i16::from_f32(1.0), 32767);
        assert_eq!(i16::from_f32(-2.0), -32767);
        assert_eq!(i16::from_f32(f32::NAN), 0);
        for v in [-32768i16, -1234, 0, 77, 32767] {
            let back = i16::from_f32(v.to_f32());
            assert!((i32::from(back) - i32::from(v)).abs() <= 1, "{v} -> {back}");
        }
    }

    #[test]
    fn u16_conversion() {
        assert_eq!(32768u16.to_f32(), 0.0);
        assert_eq!(0u16.to_f32(), -1.0);
        assert!((65535u16.to_f32() - 1.0).abs() < 1e-4);
        assert_eq!(u16::from_f32(0.0), 32768);
        assert_eq!(u16::from_f32(f32::NAN), 32768);
        for v in [0u16, 1000, 32768, 40000, 65535] {
            let back = u16::from_f32(v.to_f32());
            assert!((i32::from(back) - i32::from(v)).abs() <= 1, "{v} -> {back}");
        }
    }

    #[test]
    fn f32_output_is_sanitised() {
        assert_eq!(f32::from_f32(f32::NAN), 0.0);
        assert_eq!(f32::from_f32(3.0), 1.0);
        assert_eq!(f32::from_f32(0.3), 0.3);
    }
}
