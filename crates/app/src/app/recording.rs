//! Thu thử 5 giây rồi nghe lại bản gốc / bản đã đổi.
//!
//! Vì sao đòi engine đang chạy thay vì tự bật tạm: bật tạm phải đi qua máy trạng thái `Link`
//! (generation, Waiting, lỗi mở thiết bị) và mở mic khi người dùng không ngờ; hướng dẫn "bật
//! Đổi giọng trước" thì gọn và đúng ý "thu những gì đang đi vào mic ảo".

use super::*;

impl TimbreApp {
    /// Bấm "Thu thử 5 giây".
    pub fn start_recording(&mut self, cx: &mut Context<Self>) {
        if self.demo {
            return;
        }
        if self.session.is_none() {
            return;
        }
        self.stop_listening();
        if self.session.as_ref().is_some_and(|s| s.recorder.arm()) {
            self.rec_ui = RecUi::Recording(0.0);
        }
        cx.notify();
    }

    /// Bỏ kết quả thu thử (hoặc huỷ lần thu đang chạy).
    pub fn discard_recording(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = &self.session {
            s.recorder.cancel();
        }
        self.stop_listening();
        self.rec_ui = RecUi::Idle;
        cx.notify();
    }

    /// Đang nghe bản này (đã phát chưa hết).
    pub fn is_listening(&self, take: Take) -> bool {
        self.listening
            .as_ref()
            .is_some_and(|(t, h)| *t == take && !h.is_finished())
    }

    pub(super) fn stop_listening(&mut self) {
        if let Some((_, h)) = self.listening.take() {
            h.stop();
        }
    }

    /// "Nghe gốc" / "Nghe đã đổi": bấm lần nữa để dừng. Phát ra thiết bị nghe, KHÔNG vào mic ảo.
    pub fn listen(&mut self, take: Take, cx: &mut Context<Self>) {
        let was = self.is_listening(take);
        self.stop_listening();
        if was {
            cx.notify();
            return;
        }
        let RecUi::Ready(orig, changed) = &self.rec_ui else {
            return;
        };
        let clip = match take {
            Take::Original => Arc::clone(orig),
            Take::Changed => Arc::clone(changed),
        };
        if self.demo {
            return;
        }
        match play_clip(self.settings.monitor.as_deref(), clip, ENGINE_RATE) {
            Ok(h) => self.listening = Some((take, h)),
            Err(e) => {
                log::warn!("không phát được bản thu thử: {e}");
                self.push_notice(NoticeKind::Error, texts::rec_play_failed(&e));
            }
        }
        cx.notify();
    }

    /// Mỗi nhịp: bỏ handle phát đã hết để nút trở lại "Nghe …". Trả `true` nếu có đổi.
    pub(super) fn reap_playback(&mut self) -> bool {
        let mut changed = false;
        if self
            .listening
            .as_ref()
            .is_some_and(|(_, h)| h.is_finished())
        {
            self.listening = None;
            changed = true;
        }
        let before = self.local_play.len();
        self.local_play.retain(|(_, h)| !h.is_finished());
        changed || self.local_play.len() != before
    }
}
