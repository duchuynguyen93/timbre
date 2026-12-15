//! Soundboard: danh sách clip, giải mã nền, phát/dừng, phím tắt từng clip.

use super::*;

/// Một slider âm lượng 0..1.
fn volume_slider(cx: &mut Context<TimbreApp>, volume: f32) -> Entity<SliderState> {
    cx.new(|_| {
        SliderState::new()
            .step(0.01)
            .min(0.0)
            .max(1.0)
            .default_value(volume)
    })
}

impl TimbreApp {
    fn add_clip_slider(&mut self, id: u32, volume: f32, cx: &mut Context<Self>) {
        let state = volume_slider(cx, volume);
        let sub = cx.subscribe(&state, move |this, _, ev: &SliderEvent, cx| match ev {
            SliderEvent::Change(v) => this.set_clip_volume(id, v.end(), cx),
            SliderEvent::Release(_) => this.save_soon(),
        });
        self._subs.push(sub);
        self.clip_sliders.push((id, state));
    }

    pub fn clip_slider(&self, id: u32) -> Option<&Entity<SliderState>> {
        self.clip_sliders
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, s)| s)
    }

    /// Lúc mở app: dựng slider và giải mã lại mọi clip đã lưu ở nền (file mất → báo trong thẻ).
    pub(super) fn init_clips(&mut self, cx: &mut Context<Self>) {
        let entries = self.settings.soundboard.clips.clone();
        for c in &entries {
            self.add_clip_slider(c.id, c.volume, cx);
            if self.demo {
                self.clip_states
                    .insert(c.id, crate::demo::clip_state(&c.path));
                if crate::demo::clip_playing(&c.path) {
                    self.clips_playing.insert(c.id);
                }
            } else {
                self.clip_states.insert(c.id, ClipState::Loading);
                self.spawn_decode(c.id, c.path.clone(), false, cx);
            }
        }
    }

    fn spawn_decode(&mut self, id: u32, path: String, fresh: bool, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { crate::soundboard::decode_file(std::path::Path::new(&path)) })
                .await;
            let _ = this.update(cx, |this, cx| this.on_clip_decoded(id, res, fresh, cx));
        })
        .detach();
    }

    fn on_clip_decoded(
        &mut self,
        id: u32,
        res: Result<Vec<f32>, DecodeError>,
        fresh: bool,
        cx: &mut Context<Self>,
    ) {
        // Đã bị gỡ trong lúc giải mã.
        let Some(entry) = self.settings.soundboard.clips.iter().find(|c| c.id == id) else {
            return;
        };
        match res {
            Ok(samples) => {
                self.clip_states
                    .insert(id, ClipState::Ready(samples.into()));
            }
            Err(e) if fresh => {
                // Vừa thêm mà lỗi: không giữ rác trong danh sách, báo riêng file đó.
                let file = std::path::Path::new(&entry.path)
                    .file_name()
                    .map_or_else(|| entry.path.clone(), |f| f.to_string_lossy().into_owned());
                self.push_notice(NoticeKind::Error, texts::sb_add_failed(&file, e));
                self.drop_clip(id, cx);
            }
            Err(e) => {
                self.clip_states.insert(id, ClipState::Failed(e));
            }
        }
        cx.notify();
    }

    /// "Thêm clip…": hộp thoại chọn nhiều file; từng file được kiểm riêng.
    pub fn add_clips(&mut self, cx: &mut Context<Self>) {
        if self.demo {
            return;
        }
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let paths = match rx.await {
                Ok(Ok(Some(paths))) if !paths.is_empty() => paths,
                Ok(Ok(_)) => return,
                _ => {
                    let _ = this.update(cx, |this, cx| {
                        this.push_notice(NoticeKind::Error, texts::file_dialog_failed().to_owned());
                        cx.notify();
                    });
                    return;
                }
            };
            let _ = this.update(cx, |this, cx| this.add_clip_paths(paths, cx));
        })
        .detach();
    }

    pub(super) fn add_clip_paths(
        &mut self,
        paths: Vec<std::path::PathBuf>,
        cx: &mut Context<Self>,
    ) {
        for path in paths {
            let file = path
                .file_name()
                .map_or_else(String::new, |f| f.to_string_lossy().into_owned());
            if self.settings.soundboard.clips.len() >= MAX_CLIPS {
                self.push_notice(NoticeKind::Error, texts::t().sb_full.to_owned());
                break;
            }
            if !crate::soundboard::supported_extension(&path) {
                self.push_notice(NoticeKind::Error, texts::sb_bad_extension(&file));
                continue;
            }
            let id = self.settings.soundboard.fresh_id();
            let entry = ClipEntry {
                id,
                path: path.to_string_lossy().into_owned(),
                name: crate::soundboard::default_name(&path),
                ..ClipEntry::default()
            };
            self.add_clip_slider(id, entry.volume, cx);
            self.clip_states.insert(id, ClipState::Loading);
            self.spawn_decode(id, entry.path.clone(), true, cx);
            self.settings.soundboard.clips.push(entry);
        }
        self.save_soon();
        cx.notify();
    }

    /// Gỡ clip khỏi danh sách (dừng nếu đang phát, nhả phím tắt).
    fn drop_clip(&mut self, id: u32, cx: &mut Context<Self>) {
        self.stop_clip(id);
        self.settings.soundboard.clips.retain(|c| c.id != id);
        self.clip_sliders.retain(|(i, _)| *i != id);
        self.clip_states.remove(&id);
        self.hotkey_warn.remove(&HotkeySlot::Clip(id));
        if self.capturing == Some(HotkeySlot::Clip(id)) {
            self.capturing = None;
        }
        self.apply_hotkeys();
        self.save_soon();
        cx.notify();
    }

    pub fn remove_clip(&mut self, id: u32, cx: &mut Context<Self>) {
        self.drop_clip(id, cx);
    }

    pub fn set_clip_volume(&mut self, id: u32, v: f32, cx: &mut Context<Self>) {
        if let Some(c) = self
            .settings
            .soundboard
            .clips
            .iter_mut()
            .find(|c| c.id == id)
        {
            c.volume = v.clamp(0.0, 1.0);
            self.save_soon();
            cx.notify();
        }
    }

    pub fn set_to_headphones(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.soundboard.to_headphones = on;
        self.save_soon();
        cx.notify();
    }

    pub fn clip_playing(&self, id: u32) -> bool {
        self.clips_playing.contains(&id)
    }

    /// Phát hoặc dừng (bấm lần nữa). Chỉ khi đang chạy và clip đã giải mã xong.
    pub fn toggle_clip(&mut self, id: u32, cx: &mut Context<Self>) {
        if !self.running() {
            return;
        }
        if self.clips_playing.contains(&id) {
            self.stop_clip(id);
            cx.notify();
            return;
        }
        let Some(ClipState::Ready(clip)) = self.clip_states.get(&id).cloned() else {
            return;
        };
        let gain = self
            .settings
            .soundboard
            .clips
            .iter()
            .find(|c| c.id == id)
            .map_or(0.8, |c| c.volume);
        if self.demo {
            self.clips_playing.insert(id);
            cx.notify();
            return;
        }
        let Some(s) = &mut self.session else { return };
        if !s.play_clip(id, Arc::clone(&clip), gain) {
            return;
        }
        self.clips_playing.insert(id);
        // Khi "nghe lại" đang bật, tai nghe đã nhận clip qua mixer: phát thêm sẽ bị vang đôi.
        if self.settings.soundboard.to_headphones && !self.settings.monitor_enabled {
            self.local_play.retain(|(i, _)| *i != id);
            // Phát riêng cần cùng mức âm lượng: nhân sẵn vào bản sao nhỏ ở luồng UI.
            let scaled: Arc<[f32]> = clip.iter().map(|x| x * gain).collect();
            match play_clip(self.settings.monitor.as_deref(), scaled, ENGINE_RATE) {
                Ok(h) => self.local_play.push((id, h)),
                Err(e) => log::warn!("không phát clip ra tai nghe: {e}"),
            }
        }
        cx.notify();
    }

    fn stop_clip(&mut self, id: u32) {
        if let Some(s) = &mut self.session {
            s.stop_clip(id);
        }
        self.clips_playing.remove(&id);
        self.local_play.retain(|(i, _)| *i != id);
    }

    pub fn stop_all_clips(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = &mut self.session {
            s.stop_all_clips();
        }
        self.clips_playing.clear();
        self.local_play.clear();
        cx.notify();
    }

    pub fn open_rename_clip(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        self.end_capture(cx);
        let Some(name) = self
            .settings
            .soundboard
            .clips
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.name.clone())
        else {
            return;
        };
        let input = self.name_input(&name, window, cx);
        let sub = cx.subscribe(&input, |this, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.confirm_rename_clip(cx);
            }
        });
        self._subs.push(sub);
        self.dialog = DialogState::RenameClip {
            id,
            input,
            error: false,
        };
        cx.notify();
    }

    pub fn confirm_rename_clip(&mut self, cx: &mut Context<Self>) {
        let DialogState::RenameClip { id, input, .. } = &self.dialog else {
            return;
        };
        let id = *id;
        let raw = input.read(cx).value().to_string();
        let Some(name) = presets::clean_name(&raw) else {
            if let DialogState::RenameClip { error, .. } = &mut self.dialog {
                *error = true;
            }
            cx.notify();
            return;
        };
        if let Some(c) = self
            .settings
            .soundboard
            .clips
            .iter_mut()
            .find(|c| c.id == id)
        {
            c.name = name;
        }
        self.dialog = DialogState::None;
        self.save_soon();
        cx.notify();
    }
}
