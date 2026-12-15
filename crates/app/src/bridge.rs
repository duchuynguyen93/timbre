//! Cầu nối giữa chuỗi DSP, thu thử, soundboard và engine âm thanh.

pub mod mixer;
pub mod recorder;

use std::sync::Arc;

use rtrb::Consumer;
use timbre_dsp::{
    CalibrationShared, ChainCommand, ChainParams, ChainStatus, DenoiseEngine, LatencyMode,
    VoiceChain,
};
use timbre_engine::{Engine, EngineConfig, EngineError, Processor};

use mixer::{Mixer, Returned};
use recorder::{RecWriter, Recorder};

/// Lệnh gửi qua hàng đợi lock-free của engine: lệnh cho chuỗi DSP hoặc cho soundboard.
pub enum BridgeCommand {
    Chain(ChainCommand),
    PlayClip {
        id: u32,
        clip: Arc<[f32]>,
        gain: f32,
    },
    StopClip(u32),
    StopAll,
}

/// `VoiceChain` + thu thử + trộn soundboard dưới dạng `Processor` của engine.
pub struct ChainProcessor {
    chain: VoiceChain,
    warmed: bool,
    mixer: Mixer,
    rec: RecWriter,
}

impl ChainProcessor {
    pub fn new(chain: VoiceChain, mixer: Mixer, rec: RecWriter) -> Self {
        Self {
            chain,
            warmed: false,
            mixer,
            rec,
        }
    }
}

impl Processor for ChainProcessor {
    type Command = BridgeCommand;

    fn process(&mut self, buf: &mut [f32]) {
        if !self.warmed {
            // nnnoiseless cấp scratch theo luồng: phải khởi động ngay trên luồng audio.
            self.chain.warm_up();
            self.warmed = true;
        }
        self.rec.begin(buf, self.chain.latency_samples());
        self.chain.process(buf);
        self.rec.end(buf);
        // Soundboard cộng SAU chuỗi: clip không bị đổi giọng.
        self.mixer.mix(buf);
    }

    fn command(&mut self, cmd: BridgeCommand) {
        match cmd {
            BridgeCommand::Chain(c) => self.chain.command(c),
            BridgeCommand::PlayClip { id, clip, gain } => self.mixer.play(id, clip, gain),
            BridgeCommand::StopClip(id) => self.mixer.stop(id),
            BridgeCommand::StopAll => self.mixer.stop_all(),
        }
    }

    fn set_source_rate(&mut self, hz: u32) {
        self.chain.set_source_rate(hz);
    }

    fn latency_samples(&self) -> usize {
        self.chain.latency_samples()
    }
}

/// Một lần chạy: engine + các handle đọc trạng thái từ luồng audio.
pub struct Session {
    pub engine: Engine<ChainProcessor>,
    pub status: Arc<ChainStatus>,
    pub calibration: Arc<CalibrationShared>,
    pub recorder: Recorder,
    /// Clip đã xong trên luồng audio, chờ UI thả.
    returned: Consumer<Returned>,
}

impl Session {
    /// Dựng VoiceChain mới theo `mode` + bộ lọc ồn `denoise` với `params`, rồi mở thiết bị.
    /// Strong dựng mất vài trăm ms: gọi ở luồng nền.
    pub fn start(
        config: EngineConfig,
        mode: LatencyMode,
        denoise: DenoiseEngine,
        params: ChainParams,
        bypass: bool,
    ) -> Result<Self, EngineError> {
        let mut chain = VoiceChain::with_denoise(mode, denoise);
        chain.command(ChainCommand::SetParams(params));
        chain.command(ChainCommand::SetBypass(bypass));
        // Lấy handle trước khi chain bị chuyển vào engine.
        let status = chain.status();
        let calibration = chain.calibration();
        let (mixer, returned) = Mixer::new();
        let (recorder, writer) = recorder::recorder();
        let engine = Engine::start(config, ChainProcessor::new(chain, mixer, writer))?;
        Ok(Self {
            engine,
            status,
            calibration,
            recorder,
            returned,
        })
    }

    /// `false` khi hàng đợi lệnh đầy (lệnh bị bỏ).
    pub fn send(&mut self, cmd: ChainCommand) -> bool {
        self.engine.send(BridgeCommand::Chain(cmd))
    }

    pub fn play_clip(&mut self, id: u32, clip: Arc<[f32]>, gain: f32) -> bool {
        self.engine.send(BridgeCommand::PlayClip { id, clip, gain })
    }

    pub fn stop_clip(&mut self, id: u32) -> bool {
        self.engine.send(BridgeCommand::StopClip(id))
    }

    pub fn stop_all_clips(&mut self) -> bool {
        self.engine.send(BridgeCommand::StopAll)
    }

    /// Rút id các clip vừa xong và thả `Arc` của chúng ở đây (luồng UI).
    pub fn take_finished(&mut self) -> Vec<u32> {
        let mut ids = Vec::new();
        while let Ok(r) = self.returned.pop() {
            ids.push(r.id);
        }
        ids
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_send<T: Send>() {}

    /// `Session` (gồm `VoiceChain`) được dựng ở luồng nền rồi chuyển sang luồng audio: phải `Send`.
    #[test]
    fn session_crosses_threads() {
        assert_send::<Session>();
    }

    fn processor() -> (ChainProcessor, Consumer<Returned>, Recorder) {
        let mut chain = VoiceChain::new(LatencyMode::Balanced);
        chain.command(ChainCommand::SetBypass(false));
        let (mixer, back) = Mixer::new();
        let (rec, writer) = recorder::recorder();
        (ChainProcessor::new(chain, mixer, writer), back, rec)
    }

    /// Soundboard đi qua lệnh của engine, nằm SAU chuỗi: giọng im thì ra đúng clip × gain.
    #[test]
    fn clip_command_mixes_after_the_chain() {
        let (mut p, mut back, _) = processor();
        let clip: Arc<[f32]> = vec![0.25; 300].into();
        let mut warm = [0.0f32; 512];
        p.process(&mut warm);
        p.command(BridgeCommand::PlayClip {
            id: 3,
            clip: Arc::clone(&clip),
            gain: 0.5,
        });
        let mut buf = [0.0f32; 200];
        p.process(&mut buf);
        assert!(
            buf.iter().all(|s| (s - 0.125).abs() < 1e-3),
            "{:?}",
            &buf[..4]
        );
        let mut buf = [0.0f32; 200];
        p.process(&mut buf);
        assert!((buf[99] - 0.125).abs() < 1e-3);
        assert!(buf[100..].iter().all(|s| s.abs() < 1e-3));
        assert_eq!(back.pop().map(|r| r.id).ok(), Some(3));
    }

    /// Thu thử ghi bản gốc (mic) và bản sau chuỗi, đều đủ 5 s.
    #[test]
    fn recording_captures_original_and_processed() {
        let (mut p, _back, rec) = processor();
        let mut warm = [0.0f32; 512];
        p.process(&mut warm);
        assert!(rec.arm());
        let mut t = 0usize;
        while rec.busy() {
            let mut buf = [0.0f32; 480];
            for (i, s) in buf.iter_mut().enumerate() {
                *s = 0.3 * ((t + i) as f32 * 0.05).sin();
            }
            p.process(&mut buf);
            t += 480;
            assert!(t < recorder::REC_FRAMES + 48_000, "không bao giờ xong");
        }
        let (orig, proc) = rec.take().unwrap();
        assert_eq!(orig.len(), recorder::REC_FRAMES);
        assert_eq!(proc.len(), recorder::REC_FRAMES);
        let peak = |v: &[f32]| v.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((peak(&orig) - 0.3).abs() < 0.01, "{}", peak(&orig));
        assert!(peak(&proc) > 0.01);
    }
}
