//! Thu thử 5 giây rồi nghe lại bản gốc / bản đã đổi.
//!
//! Vì sao đòi engine đang chạy thay vì tự bật tạm: bật tạm phải đi qua máy trạng thái `Link`
//! (generation, Waiting, lỗi mở thiết bị) và mở mic khi người dùng không ngờ; hướng dẫn "bật
//! Đổi giọng trước" thì gọn và đúng ý "thu những gì đang đi vào mic ảo".

use super::*;
use crate::audition::render_take;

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
        self.render_cache = None;
        self.rec_ui = RecUi::Idle;
        cx.notify();
    }

    /// Đang nghe bản này (đã phát chưa hết).
    pub fn is_listening(&self, take: Take) -> bool {
        self.listening
            .as_ref()
            .is_some_and(|(t, h)| *t == take && !h.is_finished())
    }

    /// Đang dựng hoặc đang phát bản đã đổi: đổi preset/slider lúc này thì nghe lại ngay với âm mới.
    pub fn auditioning(&self) -> bool {
        self.rendering || self.is_listening(Take::Changed)
    }

    /// Dừng mọi việc nghe và huỷ lần dựng đang bay (kết quả của nó về sau sẽ bị bỏ).
    pub(super) fn stop_listening(&mut self) {
        self.take_gen += 1;
        self.rendering = false;
        self.audition_due = None;
        if let Some((_, h)) = self.listening.take() {
            h.stop();
        }
    }

    /// "Nghe gốc" / "Nghe đã đổi": bấm lần nữa để dừng. Phát ra thiết bị nghe, KHÔNG vào mic ảo.
    /// Bản đã đổi luôn dựng từ bản gốc bằng preset đang chọn lúc bấm (chạy được cả khi Đổi giọng tắt).
    pub fn listen(&mut self, take: Take, cx: &mut Context<Self>) {
        let was = match take {
            Take::Original => self.is_listening(Take::Original),
            Take::Changed => self.auditioning(),
        };
        self.stop_listening();
        if was {
            cx.notify();
            return;
        }
        let RecUi::Ready(orig, _) = &self.rec_ui else {
            return;
        };
        let orig = Arc::clone(orig);
        if self.demo {
            return;
        }
        match take {
            Take::Original => self.play_take(Take::Original, orig),
            Take::Changed => self.start_changed(cx),
        }
        cx.notify();
    }

    /// Debounce xong: đang nghe bản đã đổi thì dựng lại với tham số hiện tại và phát từ đầu.
    pub(super) fn restart_audition(&mut self, cx: &mut Context<Self>) {
        if self.demo || !self.auditioning() {
            return;
        }
        self.stop_listening();
        self.start_changed(cx);
        cx.notify();
    }

    fn play_take(&mut self, take: Take, clip: Arc<[f32]>) {
        match play_clip(self.settings.monitor.as_deref(), clip, ENGINE_RATE) {
            Ok(h) => self.listening = Some((take, h)),
            Err(e) => {
                log::warn!("không phát được bản thu thử: {e}");
                self.push_notice(NoticeKind::Error, texts::rec_play_failed(&e));
            }
        }
    }

    /// Phát bản đã đổi bằng preset hiện tại: dùng bản dựng sẵn nếu cùng tham số, không thì dựng ở luồng nền.
    fn start_changed(&mut self, cx: &mut Context<Self>) {
        let RecUi::Ready(orig, rate) = &self.rec_ui else {
            return;
        };
        let (orig, rate) = (Arc::clone(orig), *rate);
        let key = RenderKey {
            params: self.merged(),
            mode: self.settings.latency_mode,
            denoise: self.settings.denoise_engine,
        };
        if let Some((k, clip)) = &self.render_cache
            && *k == key
        {
            let clip = Arc::clone(clip);
            self.play_take(Take::Changed, clip);
            return;
        }
        self.rendering = true;
        let generation = self.take_gen;
        cx.spawn(async move |this, cx| {
            let clip = cx
                .background_executor()
                .spawn(async move { render_take(&orig, rate, key) })
                .await;
            let _ = this.update(cx, |this, cx| this.on_rendered(generation, key, clip, cx));
        })
        .detach();
    }

    fn on_rendered(
        &mut self,
        generation: u64,
        key: RenderKey,
        clip: Arc<[f32]>,
        cx: &mut Context<Self>,
    ) {
        // Người dùng đã dừng/huỷ/đổi sang việc khác trong lúc dựng: không phát.
        if generation != self.take_gen {
            return;
        }
        self.rendering = false;
        self.render_cache = Some((key, Arc::clone(&clip)));
        self.play_take(Take::Changed, clip);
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
