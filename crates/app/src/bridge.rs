//! Cầu nối giữa chuỗi DSP và engine âm thanh.

use std::sync::Arc;

use timbre_dsp::{
    CalibrationShared, ChainCommand, ChainParams, ChainStatus, LatencyMode, VoiceChain,
};
use timbre_engine::{Engine, EngineConfig, EngineError, Processor};

/// `VoiceChain` dưới dạng `Processor` của engine.
pub struct ChainProcessor {
    chain: VoiceChain,
    warmed: bool,
}

impl ChainProcessor {
    pub fn new(chain: VoiceChain) -> Self {
        Self {
            chain,
            warmed: false,
        }
    }
}

impl Processor for ChainProcessor {
    type Command = ChainCommand;

    fn process(&mut self, buf: &mut [f32]) {
        if !self.warmed {
            // nnnoiseless cấp scratch theo luồng: phải khởi động ngay trên luồng audio.
            self.chain.warm_up();
            self.warmed = true;
        }
        self.chain.process(buf);
    }

    fn command(&mut self, cmd: ChainCommand) {
        self.chain.command(cmd);
    }

    fn set_source_rate(&mut self, hz: u32) {
        self.chain.set_source_rate(hz);
    }

    fn latency_samples(&self) -> usize {
        self.chain.latency_samples()
    }
}

/// Một lần chạy: engine + hai handle đọc trạng thái từ luồng audio.
pub struct Session {
    pub engine: Engine<ChainProcessor>,
    pub status: Arc<ChainStatus>,
    pub calibration: Arc<CalibrationShared>,
}

impl Session {
    /// Dựng VoiceChain mới theo `mode` với `params`, rồi mở thiết bị.
    pub fn start(
        config: EngineConfig,
        mode: LatencyMode,
        params: ChainParams,
        bypass: bool,
    ) -> Result<Self, EngineError> {
        let mut chain = VoiceChain::new(mode);
        chain.command(ChainCommand::SetParams(params));
        chain.command(ChainCommand::SetBypass(bypass));
        // Lấy handle trước khi chain bị chuyển vào engine.
        let status = chain.status();
        let calibration = chain.calibration();
        let engine = Engine::start(config, ChainProcessor::new(chain))?;
        Ok(Self {
            engine,
            status,
            calibration,
        })
    }

    /// `false` khi hàng đợi lệnh đầy (lệnh bị bỏ).
    pub fn send(&mut self, cmd: ChainCommand) -> bool {
        self.engine.send(cmd)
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
}
