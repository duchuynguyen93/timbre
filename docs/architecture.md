# Kiến trúc Timbre

Cách tổ chức học theo playbook Arke (chỉ học cách tổ chức, không chép code): các tầng, phụ thuộc chỉ đi xuống,
`app` là library, design system tách riêng.

## Các crate

| Crate | Tên | Vai trò | Phụ thuộc | GPUI |
|---|---|---|---|---|
| `crates/stretch` | `timbre-stretch` | Signalsmith Stretch (C++ header-only) qua FFI viết tay | — | không |
| `crates/dsp` | `timbre-dsp` | DSP thuần: `VoiceChain`, preset, Clear Mic, hiệu chỉnh; không I/O | `timbre-stretch` | không |
| `crates/engine` | `timbre-engine` | cpal: mic → `Processor` → cable (+ nghe lại); ring buffer, bù lệch đồng hồ, đo mức | — (qua trait `Processor`) | không |
| `crates/platform` | `timbre-platform` | Mọi lời gọi hệ điều hành/mạng: tải + kiểm SHA-256 + giải nén gói VB-Cable (`cable`), mở bộ cài với UAC (`elevate`), khay hệ thống (`tray`, crate `tray-icon`), phím tắt toàn cục (`hotkey`, crate `global-hotkey`; kiểu `Chord` parse/format thuần), shortcut khởi động cùng Windows (`autostart`), một phiên duy nhất (`instance`), ẩn/hiện cửa sổ chính (`main_window`), thư mục dữ liệu (`paths`). Mỗi mục là facade + bản thật + `unported.rs` cho OS chưa port (`tray`/`hotkey` có bản thật cả macOS để dev) | — | không |
| `crates/ui` | `timbre-ui` | Design system: token theo vai trò (`theme.rs`) + component dùng chung | GPUI | có |
| `crates/app` | `timbre` | Library + bin: cửa sổ, ba tab, cài đặt, preset người dùng, nối engine ↔ UI | tất cả | có |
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
3. **Chuỗi giao diện** (tiếng Việt) gom ở `crates/app/src/texts.rs`; thêm ngôn ngữ = thêm một bản file đó.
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
- `cargo clippy -p timbre -p timbre-ui --all-targets -- -D warnings`.
- Unit test logic không-UI: `settings`, `presets` (ghép preset+mic, tên file an toàn, kho preset),
  `knobs` (thang slider khớp giới hạn DSP), `meters`, `files` (ghi nguyên tử).

## Luồng chính trong `timbre`

```
UI (render)  ◄── state ── TimbreApp ── tick(timer) ──► Session { Engine<ChainProcessor>, ChainStatus, CalibrationShared }
   │ listener                │ save (debounce 600 ms)         ▲
   ▼                         ▼                                 │ ChainCommand::SetParams / SetBypass / StartCalibration
 method có cx.notify()   settings.json, presets/*.json    luồng audio (VoiceChain, warm_up lần process đầu)
```

- `bridge.rs`: `ChainProcessor` (impl `timbre_engine::Processor`) và `Session::start`. Lấy `status()` và
  `calibration()` trước khi chuyển chain vào engine.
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
`ChainProcessor`) phải `Send`: `VoiceChain` có thể chứa mô hình tract (`Rc`) nên `bridge.rs` bọc nó trong `MovedOnce`
với `unsafe impl Send` có lý do; chỗ bảo đảm đúng là `timbre-dsp` (xem docs plan). Test `Send` ở `bridge.rs` chỉ canh các
trường còn lại của `Session`. Chính sách lỗi: bấm tay mà lỗi → về Off + banner
đỏ như cũ; tự bật lúc mở app hoặc dựng lại sau khi thiết bị rớt mà lỗi → ở lại Waiting, không banner. Waiting dò
`list_inputs/list_outputs` mỗi 2 s (không chồng hai lần dò) và dựng lại khi `devices_present` đúng.

## Cài mic ảo (một nút)

`app/src/cable_install.rs` chạy `timbre_platform::cable::prepare` + `launch` trên một thread tên `cable-install`;
tiến độ qua atomic, kết quả cuối qua channel. Timer của `TimbreApp` đọc (nhịp 100 ms khi đang chạy) rồi
`cx.notify()`; `render` không gọi platform. Trạng thái: `CableUi` = Idle → Downloading → Launching → Launched | Failed.
Nút chỉ hiện trên Windows (`cfg!(windows)`); macOS giữ ghi chú BlackHole. Banner "chưa có mic ảo" nhớ trạng thái
đóng ở `settings.cable_banner_dismissed`. Test chạy thật mạng: `cargo test -p timbre-platform -- --ignored`.

Windows chưa kiểm bằng `cargo check -p timbre-platform --target x86_64-pc-windows-msvc` ngay trên Mac được vì
`aws-lc-sys` (rustls của `ureq`) cần C toolchain Windows; phần `elevate/windows.rs` kiểm riêng với `windows-sys`.

## Chế độ minh hoạ cho dev

`TIMBRE_DEMO=1` dùng thiết bị và số đo giả (không mở mic, không ghi cài đặt) để chụp màn hình;
`TIMBRE_TAB=voice|mic|devices|settings` mở thẳng một tab; `TIMBRE_DEMO_STATE=waiting|starting|off` giả lập trạng thái kết nối; `TIMBRE_DEMO_CABLE=missing|downloading|launched|failed|failed-hash|failed-uac`
(cùng `TIMBRE_DEMO=1`) giả lập nhánh Windows chưa có VB-Cable, không tải thật. Xem `crates/app/src/demo.rs`.

## Chưa có (so với playbook)

- Bản sáng của palette, locale tiếng Anh, `[workspace.lints]`/`clippy.toml`, CI chụp cửa sổ: chưa làm.
- Đổi thiết bị mặc định của hệ thống khi đang dùng "Mặc định": engine không tự dựng lại (chỉ xử lý thiết bị rớt).
