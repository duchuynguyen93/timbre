//! Pitch/formant shifter mono dựa trên Signalsmith Stretch (C++ vendored, MIT).
//!
//! `process` không cấp phát, an toàn gọi trong callback thời gian thực.

use std::ffi::c_int;

#[repr(C)]
struct Handle {
    _private: [u8; 0],
}

unsafe extern "C" {
    fn timbre_stretch_create(block: c_int, interval: c_int) -> *mut Handle;
    fn timbre_stretch_create_preset_default(sample_rate: f32) -> *mut Handle;
    fn timbre_stretch_create_preset_cheaper(sample_rate: f32) -> *mut Handle;
    fn timbre_stretch_destroy(h: *mut Handle);
    fn timbre_stretch_reset(h: *mut Handle);
    fn timbre_stretch_input_latency(h: *const Handle) -> usize;
    fn timbre_stretch_output_latency(h: *const Handle) -> usize;
    fn timbre_stretch_set_transpose_factor(h: *mut Handle, mult: f32, tonality_limit: f32);
    fn timbre_stretch_set_formant_factor(h: *mut Handle, mult: f32, compensate_pitch: c_int);
    fn timbre_stretch_set_formant_base(h: *mut Handle, hz: f32);
    fn timbre_stretch_process(
        h: *mut Handle,
        input: *mut f32,
        n_in: usize,
        output: *mut f32,
        n_out: usize,
    );
}

/// Bộ đổi cao độ / formant một kênh.
pub struct Stretch {
    h: *mut Handle,
}

// SAFETY: handle chỉ được dùng từ một luồng tại một thời điểm (`&mut self`), không có trạng thái
// thread-local nào bên C++.
unsafe impl Send for Stretch {}

fn semitones_to_factor(st: f32) -> f32 {
    (st / 12.0).exp2()
}

impl Stretch {
    fn from_raw(h: *mut Handle) -> Self {
        assert!(!h.is_null(), "timbre-stretch: khởi tạo thất bại");
        Self { h }
    }

    /// Cấu hình tay: `block` và `interval` tính bằng mẫu.
    pub fn new(block: usize, interval: usize) -> Self {
        // SAFETY: hàm C++ chỉ nhận hai số nguyên, trả con trỏ mới (hoặc null, `from_raw` kiểm).
        let h = unsafe { timbre_stretch_create(block as c_int, interval as c_int) };
        Self::from_raw(h)
    }

    /// Preset mặc định của Signalsmith (block 0.12 s, interval 0.03 s).
    pub fn preset_default(sample_rate: f32) -> Self {
        // SAFETY: hàm C++ chỉ nhận một số thực, trả con trỏ mới (hoặc null, `from_raw` kiểm).
        let h = unsafe { timbre_stretch_create_preset_default(sample_rate) };
        Self::from_raw(h)
    }

    /// Preset rẻ hơn (block 0.1 s, interval 0.04 s, chia tải tính toán).
    pub fn preset_cheaper(sample_rate: f32) -> Self {
        // SAFETY: hàm C++ chỉ nhận một số thực, trả con trỏ mới (hoặc null, `from_raw` kiểm).
        let h = unsafe { timbre_stretch_create_preset_cheaper(sample_rate) };
        Self::from_raw(h)
    }

    /// Tổng độ trễ (input + output) tính bằng mẫu.
    pub fn latency(&self) -> usize {
        // SAFETY: `self.h` khác null và còn sống đến khi `Drop`.
        let input = unsafe { timbre_stretch_input_latency(self.h) };
        // SAFETY: như trên.
        let output = unsafe { timbre_stretch_output_latency(self.h) };
        input + output
    }

    pub fn set_transpose_semitones(&mut self, semitones: f32) {
        self.set_transpose_factor(semitones_to_factor(semitones));
    }

    pub fn set_transpose_factor(&mut self, factor: f32) {
        // SAFETY: `self.h` khác null và còn sống; `&mut self` bảo đảm không ai dùng đồng thời.
        unsafe { timbre_stretch_set_transpose_factor(self.h, factor, 0.0) }
    }

    /// Dịch formant; `compensate_pitch = true` để formant độc lập với transpose.
    pub fn set_formant_semitones(&mut self, semitones: f32) {
        let factor = semitones_to_factor(semitones);
        // SAFETY: `self.h` khác null và còn sống; `&mut self` bảo đảm không ai dùng đồng thời.
        unsafe {
            timbre_stretch_set_formant_factor(self.h, factor, 1);
        }
    }

    /// Ước lượng f0 cho phân tích formant; 0 = tự dò.
    pub fn set_formant_base(&mut self, hz: f32) {
        // SAFETY: `self.h` khác null và còn sống; `&mut self` bảo đảm không ai dùng đồng thời.
        unsafe { timbre_stretch_set_formant_base(self.h, hz) }
    }

    /// Xử lý một khối; `input` và `output` cùng độ dài. `input` không bị sửa.
    pub fn process(&mut self, input: &[f32], output: &mut [f32]) {
        assert_eq!(input.len(), output.len(), "input/output phải cùng độ dài");
        if input.is_empty() {
            return;
        }
        // SAFETY: `self.h` khác null và còn sống; hai slice cùng độ dài `len` và hợp lệ suốt lời gọi.
        // Wrapper C++ nhận con trỏ không const nhưng chỉ đọc input, nên `cast_mut` không gây ghi.
        unsafe {
            timbre_stretch_process(
                self.h,
                input.as_ptr().cast_mut(),
                input.len(),
                output.as_mut_ptr(),
                output.len(),
            );
        }
    }

    pub fn reset(&mut self) {
        // SAFETY: `self.h` khác null và còn sống; `&mut self` bảo đảm không ai dùng đồng thời.
        unsafe { timbre_stretch_reset(self.h) }
    }
}

impl Drop for Stretch {
    fn drop(&mut self) {
        // SAFETY: `self.h` do `timbre_stretch_create*` trả về và chưa bị huỷ; `Drop` chạy đúng một lần.
        unsafe { timbre_stretch_destroy(self.h) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(f: f32, n: usize, sr: f32) -> Vec<f32> {
        (0..n)
            .map(|i| 0.5 * (std::f32::consts::TAU * f * i as f32 / sr).sin())
            .collect()
    }

    /// Ước lượng tần số bằng đếm điểm cắt không dương→âm.
    fn zero_cross_freq(x: &[f32], sr: f32) -> f32 {
        let mut first = None;
        let mut last = 0;
        let mut count = 0;
        for i in 1..x.len() {
            if x[i - 1] < 0.0 && x[i] >= 0.0 {
                if first.is_none() {
                    first = Some(i);
                } else {
                    count += 1;
                }
                last = i;
            }
        }
        count as f32 * sr / (last - first.unwrap()) as f32
    }

    #[test]
    fn transpose_octave_up() {
        let sr = 48_000.0;
        let mut s = Stretch::preset_default(sr);
        s.set_transpose_semitones(12.0);
        let n = 48_000;
        let input = sine(220.0, n, sr);
        let mut out = vec![0.0; n];
        for (i, o) in input.chunks(480).zip(out.chunks_mut(480)) {
            s.process(i, o);
        }
        let skip = s.latency() + 4800;
        let f = zero_cross_freq(&out[skip..], sr);
        assert!((f / 440.0 - 1.0).abs() < 0.02, "f = {f}");
    }

    #[test]
    fn latency_positive() {
        let s = Stretch::new(1440, 360);
        assert!(s.latency() > 0);
    }
}
