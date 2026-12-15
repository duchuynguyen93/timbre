//! Resample mono offline bằng rubato (FFT).

use audioadapter_buffers::owned::InterleavedOwned;
use rubato::{Fft, FixedSync, Resampler};

pub fn resample_mono(input: &[f32], from: u32, to: u32) -> Result<Vec<f32>, String> {
    if from == to || input.is_empty() {
        return Ok(input.to_vec());
    }
    let mut rs = Fft::<f32>::new(from as usize, to as usize, 1024, 1, FixedSync::Input)
        .map_err(|e| e.to_string())?;
    let buf =
        InterleavedOwned::new_from(input.to_vec(), 1, input.len()).map_err(|e| e.to_string())?;
    let out = rs
        .process_all(&buf, input.len(), None)
        .map_err(|e| e.to_string())?;
    // rubato làm tròn lên bằng số thực nên có thể dư 1 mẫu; chốt bằng số nguyên.
    let want = (input.len() as u64 * to as u64).div_ceil(from as u64) as usize;
    let mut data = out.take_data();
    data.resize(want, 0.0);
    Ok(data)
}
