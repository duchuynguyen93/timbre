//! VoiceChain::process không được cấp phát bộ nhớ.

mod util;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use timbre_dsp::*;
use util::*;

struct Counting;
thread_local! {
    static ARMED: Cell<bool> = const { Cell::new(false) };
    static COUNT: Cell<usize> = const { Cell::new(0) };
}

// SAFETY: delegate nguyên vẹn sang `System`, chỉ thêm đếm trong thread-local.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if ARMED.with(|a| a.get()) {
            COUNT.with(|c| c.set(c.get() + 1));
        }
        // SAFETY: `l` do caller của `GlobalAlloc::alloc` cung cấp, hợp đồng y hệt `System.alloc`.
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        // SAFETY: `p`/`l` do caller bảo đảm khớp một lần `alloc` trước đó, chuyển thẳng cho `System`.
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        if ARMED.with(|a| a.get()) {
            COUNT.with(|c| c.set(c.get() + 1));
        }
        // SAFETY: `p`/`l`/`n` do caller bảo đảm theo hợp đồng `GlobalAlloc::realloc`, chuyển thẳng cho `System`.
        unsafe { System.realloc(p, l, n) }
    }
}

#[global_allocator]
static A: Counting = Counting;

#[test]
fn process_never_allocates() {
    let src = wideband_speech(3.0);
    let presets = builtin_presets();
    for mode in [
        LatencyMode::Low,
        LatencyMode::Balanced,
        LatencyMode::Quality,
    ] {
        let mut c = VoiceChain::new(mode);
        c.set_source_rate(16_000);
        // Như engine: chain tạo ở luồng này, chạy ở luồng audio (ở đây là luồng test).
        c.warm_up();
        let calib = c.calibration();
        let mut bufs: Vec<Vec<f32>> = [0usize, 1, 7, 255, 256, 257, 480, 1000, 4096]
            .iter()
            .map(|&n| vec![0.1; n])
            .collect();
        ARMED.with(|a| a.set(true));
        c.command(ChainCommand::StartCalibration { seconds: 2.0 });
        for (k, p) in presets.iter().enumerate() {
            let mut params = p.params;
            params.denoise = true;
            params.clear.enabled = true;
            c.command(ChainCommand::SetParams(params));
            if k == 3 {
                c.command(ChainCommand::SetBypass(true));
            }
            if k == 4 {
                c.command(ChainCommand::SetBypass(false));
            }
            for chunk in src.chunks(4096) {
                for b in &mut bufs {
                    for (d, s) in b.iter_mut().zip(chunk) {
                        *d = *s;
                    }
                    c.process(b);
                }
            }
        }
        ARMED.with(|a| a.set(false));
        assert_eq!(COUNT.with(|c| c.get()), 0, "{mode:?}: process cấp phát");
        let _ = calib.state();
    }
}

#[test]
fn chain_is_send_and_warms_up_on_the_audio_thread() {
    // Như engine: tạo chain ở luồng này, chuyển sang luồng audio, warm_up ở đó rồi mới process.
    let src = wideband_speech(1.0);
    let mut c = VoiceChain::new(LatencyMode::Balanced);
    let p = ChainParams {
        denoise: true,
        pitch_semitones: 3.0,
        clear: ClearMicParams {
            enabled: true,
            ..Default::default()
        },
        ..Default::default()
    };
    c.command(ChainCommand::SetParams(p));
    let allocs = std::thread::spawn(move || {
        c.warm_up();
        let mut buf = vec![0.0f32; 480];
        COUNT.with(|c| c.set(0));
        ARMED.with(|a| a.set(true));
        for chunk in src.chunks(480) {
            buf[..chunk.len()].copy_from_slice(chunk);
            c.process(&mut buf[..chunk.len()]);
        }
        ARMED.with(|a| a.set(false));
        COUNT.with(|c| c.get())
    })
    .join()
    .unwrap();
    assert_eq!(allocs, 0, "process cấp phát sau warm_up trên luồng audio");
}

#[test]
fn strong_process_never_allocates_on_the_audio_thread() {
    // DeepFilterNet chạy ở luồng nền (tract cấp phát); luồng gọi `process` không được cấp phát.
    // Bộ đếm theo từng luồng nên cấp phát của luồng nền không tính.
    let src = wideband_speech(2.0);
    for mode in [LatencyMode::Low, LatencyMode::Balanced] {
        let mut c = VoiceChain::with_denoise(mode, DenoiseEngine::Strong);
        c.warm_up();
        c.command(ChainCommand::SetParams(ChainParams {
            denoise: true,
            pitch_semitones: 3.0,
            ..Default::default()
        }));
        let mut bufs: Vec<Vec<f32>> = [1usize, 255, 480, 1000, 4096]
            .iter()
            .map(|&n| vec![0.1; n])
            .collect();
        COUNT.with(|c| c.set(0));
        ARMED.with(|a| a.set(true));
        for chunk in src.chunks(4096) {
            for b in &mut bufs {
                for (d, s) in b.iter_mut().zip(chunk) {
                    *d = *s;
                }
                c.process(b);
            }
        }
        ARMED.with(|a| a.set(false));
        assert_eq!(COUNT.with(|c| c.get()), 0, "{mode:?}: Strong cấp phát");
    }
}
