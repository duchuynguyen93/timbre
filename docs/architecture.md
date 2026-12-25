# Kiến trúc Timbre

Cách tổ chức học theo playbook Arke (chỉ học cách tổ chức, không chép code): các tầng, phụ thuộc chỉ đi xuống,
`app` là library, design system tách riêng.

## Các crate

| Crate | Tên | Vai trò | Phụ thuộc | GPUI |
|---|---|---|---|---|
| `crates/stretch` | `timbre-stretch` | Signalsmith Stretch (C++ header-only) qua FFI viết tay | — | không |
| `crates/dsp` | `timbre-dsp` | DSP thuần: `VoiceChain`, preset, Clear Mic, hiệu chỉnh; không I/O | `timbre-stretch` | không |
| `crates/engine` | `timbre-engine` | cpal: mic → `Processor` → cable (+ nghe lại); ring buffer, bù lệch đồng hồ, đo mức | — (qua trait `Processor`) | không |
| `crates/platform` | `timbre-platform` | Mọi lời gọi hệ điều hành/mạng: tải + kiểm SHA-256 + giải nén gói VB-Cable rồi mở Explorer chọn sẵn bộ cài (`cable`), khay hệ thống (`tray`, crate `tray-icon`), phím tắt toàn cục (`hotkey`, crate `global-hotkey`; kiểu `Chord` parse/format thuần), shortcut khởi động cùng Windows (`autostart`), một phiên duy nhất (`instance`), ẩn/hiện cửa sổ chính (`main_window`), thư mục dữ liệu (`paths`), kiểm tra bản mới trên GitHub Releases + tải/kiểm SHA-256/chạy bộ cài khi người dùng bấm "Cập nhật" (`update`: bản portable không chạy bộ cài; một GET, so x.y.z, parse JSON thuần có test; tải qua `download` dùng chung với `cable`). Mỗi mục là facade + bản thật + `unported.rs` cho OS chưa port (`tray`/`hotkey` có bản thật cả macOS để dev) | — | không |
| `crates/ui` | `timbre-ui` | Design system: token theo vai trò (`theme.rs`) + component dùng chung | GPUI | có |
| `crates/app` | `timbre` | Library + bin: cửa sổ, năm tab (Giọng, Làm rõ mic, Soundboard, Thiết bị, Cài đặt), cài đặt, preset người dùng, nối engine ↔ UI | tất cả | có |
| `crates/cli` | `timbre-cli` | Render WAV, liệt kê thiết bị, chạy live (không giao diện) | dsp, engine | không |

Chiều phụ thuộc (mũi tên = "phụ thuộc vào"):

```
app ──► ui ──► gpui-kit
 │ ├──► dsp ──► stretch
 │ └──► engine
 └────► platform
cli ──► dsp, engine
```

Không gì phụ thuộc `app`. Cargo cưỡng chế chiều này. Chỉ `timbre-ui` và `timbre` kéo GPUI; engine và DSP
chạy được không cần giao diện (CLI dùng chung).

## Luật

1. **Design system.** Không màu / cỡ chữ / bo góc / khoảng cách literal ngoài `crates/ui/src/theme.rs`.
   Trong `crates/app` cấm `rgb(`, `hsla(`, `px(<số>)` (kiểm bằng test, xem dưới).
2. **Component** là `RenderOnce` nhận input tường minh, không đọc state app. Thiếu kiểu thì thêm variant ở
   `timbre-ui`, không vẽ lại trong `timbre`.
3. **Chuỗi giao diện** gom ở `crates/app/src/texts.rs`, hai ngôn ngữ (Tiếng Việt, English). Chuỗi tĩnh khai báo
   trong macro `strings!` với CẢ HAI bản (`tên: "vi", "en";`): thiếu bản en thì macro không khớp, build lỗi. Chuỗi có
   tham số là hàm `match` trên `Lang` không có nhánh `_` (thêm ngôn ngữ thì compiler chỉ ra từng chỗ). View đọc
   `texts::t().tên`; ngôn ngữ là biến toàn cục (`set_lang`), chọn từ cài đặt (Theo hệ thống dùng `sys-locale`:
   `vi*` → Tiếng Việt, khác → English) và đổi là áp ngay. Tên preset dựng sẵn dịch theo id ở `texts::preset_name`
   (dsp chỉ có tên tiếng Việt; test bắt preset mới thiếu bản dịch); preset người dùng giữ nguyên tên. Test quét
   chuỗi en không rỗng và không có dấu tiếng Việt.
4. **`render` chỉ vẽ**: không gọi engine, không đọc/ghi file, không liệt kê thiết bị. State chỉ đổi qua
   method của `TimbreApp` có `cx.notify()`. Việc định kỳ (poll `engine.stats()`, gửi tham số, lưu trễ) nằm ở
   một timer `cx.spawn` (~30 Hz khi engine chạy, 4 Hz khi rảnh và không vẽ lại).
5. **Module** theo kiểu `foo.rs` cạnh thư mục `foo/` (không `mod.rs`).
6. **Không `std::sync::Mutex/RwLock`** trong `app/` và `ui/` (cần thì dùng `parking_lot`). Hiện không có
   dữ liệu chia sẻ khoá nào: luồng audio và UI nói chuyện qua atomic/ring của engine.
7. **Lỗi hiển thị** nói chuyện gì xảy ra + làm gì (tiếng Việt); chi tiết kỹ thuật chỉ vào log.
8. **Ghi file nguyên tử** (ghi tạm rồi rename); file hỏng → log + mặc định, không crash.

## Kiểm luật bằng gì

- `crates/app/src/source_check.rs`: test quét nguồn của `crates/app/src`, bắt `rgb(`/`rgba(`/`hsla(`,
  `px(<số>`, `Mutex`/`RwLock`, và chuỗi có dấu (UI) ngoài `texts.rs`. Có bảng `EXCEPTIONS` (file, dấu hiệu,
  lý do) cho ngoại lệ chính đáng; hiện rỗng. Phần `#[cfg(test)]` cuối file không bị quét.
- `[workspace.lints]` ở `Cargo.toml` gốc (mọi crate có `[lints] workspace = true`), chạy bằng
  `cargo clippy --workspace --all-targets -- -D warnings` (thêm `-p timbre-platform --target x86_64-pc-windows-msvc`
  để soi code `cfg(windows)`):
  - rust: `unsafe_op_in_unsafe_fn`, `unused_must_use` = deny.
  - clippy deny: `todo`, `unimplemented`, `dbg_macro`, `undocumented_unsafe_blocks` + `multiple_unsafe_ops_per_block`
    (mỗi `unsafe` một thao tác kèm `// SAFETY:`), `missing_safety_doc`, `mod_module_files` (`foo.rs` cạnh `foo/`),
    `arc_with_non_send_sync`.
  - clippy warn (thành lỗi nhờ `-D warnings`): `unwrap_used`, `expect_used`, `map_err_ignore`, `clone_on_ref_ptr`,
    `redundant_clone`, `or_fun_call`, `use_self`, `allow_attributes_without_reason`, `print_stdout`, `print_stderr`.
  - Không bật nhóm `pedantic`: với mã DSP nó đòi rải `#[expect]` cho cast/so sánh float ở mọi vòng lặp mẫu.
  - Ngoại lệ phải là `#[expect(lint, reason = "...")]` (không dùng `#[allow]` trần). Còn lại: `expect_used` ở
    chỗ bất biến (model nhúng sẵn, hình dạng mảng cố định, tạo luồng nền), `print_*` trong `timbre-cli` + example/bench,
    `unwrap_used` trong helper của thư mục `tests/` (clippy chỉ miễn cho `#[test]`/`cfg(test)`).
    Reason của crate `app` phải viết ASCII vì `source_check` cấm chuỗi có dấu ngoài `texts.rs`.
- `clippy.toml`: miễn `unwrap`/`expect`/`print` trong test; `disallowed-types` cấm `std::sync::Mutex/RwLock/Condvar`
  → dùng `parking_lot` (đang dùng ở `timbre-engine`, `timbre-vc`; chỉ ở chỗ ngoài callback thời gian thực).
- `theme.rs`: test tính tương phản WCAG (chữ thường ≥ 4.5:1) cho các cặp chữ/nền chính ở cả hai palette.
- Unit test logic không-UI: `settings`, `presets` (ghép preset+mic, tên file an toàn, kho preset),
  `knobs` (thang slider khớp giới hạn DSP), `meters`, `files` (ghi nguyên tử), `transfer` (xuất/nhập preset:
  round-trip, file hỏng, sai format, quá 64 KB, trùng tên).

## Luồng chính trong `timbre`

```
UI (render)  ◄── state ── TimbreApp ── tick(timer) ──► Session { Engine<ChainProcessor>, ChainStatus, CalibrationShared }
   │ listener                │ save (debounce 600 ms)         ▲
   ▼                         ▼                                 │ ChainCommand::SetParams / SetBypass / StartCalibration
 method có cx.notify()   settings.json, presets/*.json    luồng audio (VoiceChain, warm_up lần process đầu)
```

- `bridge.rs`: `ChainProcessor` (impl `timbre_engine::Processor`) và `Session::start`. Lấy `status()` và
  `calibration()` trước khi chuyển chain vào engine. `Command` của processor là `BridgeCommand` (bọc `ChainCommand`
  + `PlayClip`/`StopClip`/`StopAll`). Mỗi block: ghi bản gốc (thu thử) → `VoiceChain::process` → ghi bản đã đổi →
  trộn soundboard. `Session::start(config, mode, denoise, params, bypass)` dựng `VoiceChain::with_denoise`.
- Bộ lọc ồn Nhẹ/Tốt (`settings.denoise_engine`, mặc định Nhẹ): đổi khi đang chạy = `restart_if_running` (dựng lại
  session ở luồng nền như lúc bật). Chip "máy yếu" dựa trên `mic_info::UnderrunWatch` (hàm thuần): `denoise_underruns`
  phải tăng 3 nhịp 1 s liên tiếp mới báo; reset khi dựng lại session.
- `mic_info.rs`: quyết định thuần (có test) cho badge/banner mic băng hẹp: tần số gốc ≤ 16 kHz, HOẶC đang chạy và cắt
  dò được trong (0, 9 kHz). Tên thiết bị chỉ quyết định đuôi "(Bluetooth)".

## Thu thử và Soundboard

**Thu thử 5 giây** (`bridge/recorder.rs`): hai bộ đệm `AtomicU32` (bản gốc trước chuỗi, bản đã đổi sau chuỗi và
trước soundboard) cấp phát sẵn lúc dựng `Session`; luồng audio chỉ `store` atomic, không cấp phát, không khoá.
Trạng thái `Idle → Armed (UI) → Recording → Done (audio) → Idle (UI lấy)`; luồng audio tự đặt lại số đếm khi nhận
`Armed` nên UI không tranh ghi. Bản đã đổi bỏ `latency_samples()` mẫu đầu để hai bản cùng nội dung. Chỉ thu khi
đang BẬT (bật tạm sẽ phải đi qua `Link`, mở mic ngoài ý muốn). Nghe lại bằng `timbre_engine::play_clip` ra
`settings.monitor` (không có thì loa mặc định), không bao giờ vào mic ảo.

**`play_clip(device, Arc<[f32]>, rate) -> PlaybackHandle`** (`engine/playback.rs`): một luồng riêng giữ stream cpal,
tự dừng khi hết clip; `PlaybackHandle::stop()`/`is_finished()`. Phần thuần `ClipRenderer` đọc clip theo khối, resample
bằng `PullResampler` nếu tần số thiết bị ≠ tần số clip (xả đuôi bằng số 0), upmix bằng `upmix_mono`.

**Soundboard** (`bridge/mixer.rs`, `soundboard.rs`, `app/clips.rs`, `view/soundboard.rs`): clip giải mã (symphonia:
wav, mp3, ogg/vorbis, flac, dừng ngay khi quá 30 s) + resample 48 kHz mono ở luồng nền (tối đa 32 clip); settings chỉ
lưu đường dẫn gốc, tên, âm lượng, phím tắt; mở app giải mã lại, file mất = "Không tìm thấy file". `Mixer` chạy
trên luồng audio SAU chuỗi (clip không bị đổi giọng): tối đa 4 giọng (clip thứ 5 đẩy clip cũ nhất), limiter mềm
(đường thẳng tới 0.8, tiệm cận 0.99) chỉ bật khi có clip, không cấp phát. `Arc` clip không bao giờ bị thả ở luồng
audio: clip hết/dừng/bị đẩy ra đi qua ring ngược (`Returned`, 1024 chỗ ≫ hàng lệnh 256) để UI rút mỗi nhịp và thả;
nếu ring đầy (không thể xảy ra) thì `mem::forget` còn hơn free trên luồng audio. Engine đẩy cùng một block vào ring
main lẫn monitor nên khi "Nghe lại giọng đã đổi" bật, tai nghe đã nghe clip qua mixer; "Phát cả vào tai nghe của tôi"
chỉ có tác dụng khi nghe lại TẮT (phát riêng bằng `play_clip`). Phím tắt clip: tag `1000 + id`, dừng tất cả: tag 2.

- Đổi thiết bị / chế độ độ trễ / nghe lại khi đang chạy: dừng engine, dựng lại `VoiceChain(mode)` + `Engine`
  với tham số hiện tại.
- Tham số gửi xuống = phần giọng của preset/chỉnh tay + phần mic (gain vào, lọc ồn, Clear Mic) là cài đặt riêng,
  không đổi khi chọn preset (`presets::merge`).

## Chạy nền, khay, phím tắt (nhóm 1 của v2)

- **Giữ app sống khi đóng cửa sổ.** `TimbreApp` (engine, timer) là view gốc của cửa sổ GPUI, huỷ cửa sổ là mất nó;
  GPUI 0.3.11 cũng chưa có `hide` cho cửa sổ trên Windows (`Platform::hide` rỗng). Nên `window.on_window_should_close`
  trả `false` rồi **ẩn** cửa sổ thay vì huỷ nó:
  Windows ẩn bằng `platform::main_window` (`ShowWindow(SW_HIDE)` lên cửa sổ GPUI của chính tiến trình, lọc theo pid
  vì class `Zed::Window` trùng với Zed thật; GPUI Windows chưa cài `hide`), macOS dùng `cx.hide()`. Mở lại từ khay:
  `main_window::show` (Windows) hoặc `cx.activate(true)` + `window.activate_window()`. Cờ `quitting` cho `should_close`
  trả `true` khi thoát thật. Không có khay (OS chưa port, hoặc tạo lỗi) thì X đóng thật. Lần X đầu hiện `Dialog` báo
  "vẫn chạy ở khay" (Windows không có balloon trong `tray-icon`).
- **Khay + phím tắt đi qua channel.** `Tray` và `Hotkeys` tạo trên luồng chính (nơi GPUI chạy vòng lặp message); timer
  của `TimbreApp` (100 ms khi rảnh/ẩn, 33 ms khi đang vẽ) gọi `poll()` và xử lý trong `tick`, nên mọi thao tác tới state
  qua cùng các method có `cx.notify()` như nút bấm. Timer chạy bằng `cx.spawn_in(window)` vì áp preset yêu thích cần
  `&mut Window` (đồng bộ slider). Cửa sổ ẩn thì không `notify` (không vẽ); cờ `hidden` tự xoá khi cửa sổ active lại (macOS mở bằng Dock).
  Thoát thật (`prepare_to_quit`): lưu nốt thay đổi chờ, dừng engine, gỡ khay + phím tắt.
- **Phím tắt** lưu chuỗi ("Ctrl+Alt+V") trong `settings.json`; `Chord::parse/Display` ở platform có unit test, app không
  thấy kiểu của `global-hotkey`. Đang ghi tổ hợp thì gỡ hết đăng ký (OS không nuốt phím), root view bắt `on_key_down`.
  `Favorite(n)` chỉ đăng ký khi đã có preset yêu thích thứ n.
- **Một phiên duy nhất** (`platform::instance`, chỉ Windows): `CreateMutexW` có tên quyết ai là phiên đầu; phiên hai
  `SetEvent` vào event có tên rồi thoát; phiên đầu đọc event trong `tick` (cùng đường với menu "Mở Timbre"). Chọn event
  thay vì `FindWindow` theo class vì class của GPUI trùng Zed. macOS: bản đứng thế.
- **Khởi động cùng Windows** (`platform::autostart`): shortcut `.lnk` trong Startup (`IShellLinkW`, crate `windows` chỉ
  trong platform vì `windows-sys` không có giao diện COM), chạy trên luồng COM riêng; tham số `--background` mở với
  `WindowOptions { show: false }`.

### Kết nối engine (`link.rs`)

Máy trạng thái thuần `Link` (Off, Starting, Running, Waiting) tách khỏi GPUI/cpal và có unit test. `Engine::start` chạy
ở luồng nền qua `background_executor` (liệt kê thiết bị + mở stream mất tới cả giây); mỗi lần khởi động có `generation`
nên kết quả muộn của lần đã bị huỷ (tắt, đổi thiết bị) bị bỏ và session thừa dừng ở luồng nền. `Session` (và vì vậy
`ChainProcessor`) phải `Send`. `VoiceChain` tự là `Send` mà không cần `unsafe`: mô hình DeepFilterNet (tract, có `Rc`)
luôn được dựng và chạy trong luồng worker riêng của `timbre-dsp`, chain chỉ giữ ring buffer + atomic. Test biên dịch
`voice_chain_is_send` (dsp) và `session_crosses_threads` (app) canh điều này. Chính sách lỗi: bấm tay mà lỗi → về Off + banner
đỏ như cũ; tự bật lúc mở app hoặc dựng lại sau khi thiết bị rớt mà lỗi → ở lại Waiting, không banner. Waiting dò
`list_inputs/list_outputs` mỗi 2 s (không chồng hai lần dò) và dựng lại khi `devices_present` đúng.

## Cài mic ảo (một nút)

`app/src/cable_install.rs` chạy `timbre_platform::cable::prepare` + `reveal_setup` trên một thread tên `cable-install`;
tiến độ qua atomic, kết quả cuối qua channel. Timer của `TimbreApp` đọc (nhịp 100 ms khi đang chạy) rồi
`cx.notify()`; `render` không gọi platform. Trạng thái: `CableUi` = Idle → Downloading → Ready | Failed. Timbre không chạy bộ cài và không nâng quyền.
Nút chỉ hiện trên Windows (`cfg!(windows)`); macOS giữ ghi chú BlackHole. Banner "chưa có mic ảo" nhớ trạng thái
đóng ở `settings.cable_banner_dismissed`. Test chạy thật mạng: `cargo test -p timbre-platform -- --ignored`.

Windows chưa kiểm bằng `cargo check -p timbre-platform --target x86_64-pc-windows-msvc` ngay trên Mac được vì
`aws-lc-sys` (rustls của `ureq`) cần C toolchain Windows.

## Giao diện sáng/tối, ngôn ngữ, xuất/nhập preset, bản mới (nhóm 3-4 của v2)

- **Sáng/tối**: `theme.rs` có hai palette cho MỌI token (`colors!` đòi cả hai giá trị), chọn bằng `theme::apply(cx,
  Scheme)` (biến toàn cục + `Theme::change` của gpui-component). Cài đặt `Theme`: Theo hệ thống (đọc
  `window.appearance()`, nghe `observe_window_appearance`) / Sáng / Tối; đổi là `cx.notify()` vẽ lại ngay, không
  khởi động lại. Màu nhấn san hô và xanh Clear Mic ở bản sáng đậm hơn để đủ tương phản.
- **Xuất/nhập preset** (`transfer.rs`, hàm thuần): file `.timbre.json` = `UserPreset` + `format: "timbre-preset"`,
  `version: 1`. Hộp thoại là `cx.prompt_for_new_path` / `cx.prompt_for_paths` của GPUI; đọc/ghi chạy ở
  `background_executor`. Nhập: từ chối > 64 KB, sai format, version mới hơn; `clamped()` + bỏ phần mic; trùng tên
  thì thêm " (2)"; lỗi từng file là một banner riêng (`TimbreApp::notices`), không chặn file khác.
- **Bản mới**: `platform::update` (xem bảng crate); app kiểm sau 10 s rồi mỗi 24 h nếu bật "Tự kiểm tra bản mới",
  có nút "Kiểm tra ngay". Có bản mới → banner: "Cập nhật" (`UpdateJob` ở `update_install.rs`, mẫu `CableJob`: tải + kiểm SHA-256 +
  chạy bộ cài im lặng rồi thoát hẳn qua cùng đường với "Thoát" ở khay; không có bộ cài tải được hoặc không phải
  Windows thì "Xem bản mới" = `cx.open_url`; bản portable, tức không có `unins000.exe` cạnh exe, thì "Cập nhật" cũng chỉ `open_url` kèm thông báo), "Bỏ qua bản này" = lưu vào settings. Chỉ tải khi người dùng bấm.
  Bộ cài (`installer/timbre.iss`) chờ mutex `Local\Timbre.SingleInstance` biến mất rồi ghi đè và mở lại app (trình gỡ cũng đòi thoát Timbre và xoá lối tắt Startup);
  `release.yml` có smoke test cho đường này. Xem docs/system-changes.md.
- **Đường đi của giọng**: `Engine::route()` trả tên thiết bị thật đã mở; mic mặc định là thiết bị ảo thì engine
  chọn mic thật đầu tiên (không có thì `NoRealInput`), nghe lại cũng vậy (`devices::choose`, hàm thuần có test).
  Thẻ "Giọng của bạn đang đi" (tab Giọng) chọn một dòng trạng thái bằng `route::select_status`; mic im 3 s do
  `mic_info::SilenceWatch`.
- **Nghe đã đổi**: bản thu chỉ giữ bản gốc; `audition::render_take` dựng bản đã đổi bằng preset hiện tại ở
  luồng nền (đệm theo `RenderKey`, `take_gen` huỷ kết quả cũ; đổi preset/slider thì dựng lại sau 250 ms).

## Chế độ minh hoạ cho dev

`TIMBRE_DEMO=1` dùng thiết bị và số đo giả (không mở mic, không ghi cài đặt) để chụp màn hình;
`TIMBRE_TAB=voice|mic|soundboard|devices|settings` mở thẳng một tab; `TIMBRE_DEMO_NARROW=receiver` (mic 48 kHz mà cắt dò được ~7 kHz), `TIMBRE_DEMO_DENOISE=strong|overload`, `TIMBRE_DEMO_CLIPS=1` (clip giả), `TIMBRE_DEMO_REC=recording|done` (thu thử); `TIMBRE_LANG=vi|en`, `TIMBRE_THEME=light|dark`, `TIMBRE_DEMO_UPDATE=1|available|downloading|failed` (banner bản mới giả ở từng trạng thái, không gọi mạng), `TIMBRE_DEMO_ROUTE=virtual_mic|silent|no_cable` (thẻ "Giọng của bạn đang đi" ở trạng thái cảnh báo), `TIMBRE_DEMO_SCROLL=bottom` (cuộn tab Cài đặt / Làm rõ mic / Soundboard xuống cuối); `scripts/shoot.sh all` chụp cả bộ ảnh vào `docs/screenshots/` (macOS); `TIMBRE_DEMO_STATE=waiting|starting|off` giả lập trạng thái kết nối; `TIMBRE_DEMO_CABLE=missing|downloading|ready|failed|failed-hash`
(cùng `TIMBRE_DEMO=1`) giả lập nhánh Windows chưa có VB-Cable, không tải thật. Xem `crates/app/src/demo.rs`.

## Chưa có (so với playbook)

- CI chụp cửa sổ: nhóm 4 làm riêng.
- Menu khay đã đổi ngôn ngữ live (`Tray::set_labels`) nhưng chưa kiểm trên Windows thật.
- Đổi thiết bị mặc định của hệ thống khi đang dùng "Mặc định": engine không tự dựng lại (chỉ xử lý thiết bị rớt).
