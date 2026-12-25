# Thiết kế giao diện Timbre

Hướng: **"phòng thu ban đêm"** (palette tối) kèm một palette sáng song song (chọn Theo hệ thống / Sáng / Tối trong
tab Cài đặt). Nền graphite rất tối, bề mặt xếp lớp bằng màu đặc (không dùng opacity cho
trạng thái), một màu nhấn cho giọng nói (san hô) và một màu riêng cho Clear Mic (xanh lam nhạt). Số liệu dùng
font đơn cách. Mọi token nằm ở `crates/ui/src/theme.rs`; tài liệu này mô tả theo VAI TRÒ.

Ảnh bản sáng tiếng Việt: `light-voice.png`, `light-mic.png`, `light-devices.png`, `light-settings.png`; bản tối tiếng Anh: `en-voice.png`, `en-settings.png`; banner bản mới: `update-banner.png`, `update-card.png` (chụp bằng `scripts/shoot.sh all`).

Ảnh chụp: `docs/screenshots/tab-voice.png`, `tab-mic.png`, `tab-devices.png`, `tab-settings.png`, `state-waiting.png` (`TIMBRE_DEMO_STATE=waiting`), `favorites-star.png` (ngôi sao + số thứ tự ở tab Giọng) (chụp bằng `TIMBRE_DEMO=1`); trạng thái cài mic ảo: `cable-missing.png`, `cable-downloading.png`,
`cable-launched.png` (ảnh cũ, sẽ chụp lại), `cable-failed.png`, `cable-banner.png` (thêm `TIMBRE_DEMO_CABLE=...`).
Mic clarity / Soundboard / thu thử: `mic-clarity-vi.png`, `mic-clarity-en.png` (receiver 2.4 GHz báo 48 kHz), `soundboard-vi.png`, `soundboard-en.png`, `rec-recording.png`, `rec-done.png`.

## Màu theo vai trò

Bảng dưới là giá trị bản TỐI. Bản sáng nằm cạnh trong `theme.rs` (`colors!`: `tên = tối / sáng`) và theo cùng vai
trò: nền sáng xám lạnh (`frame` #E8EAEE, `paper` #F2F3F6, thẻ/dialog trắng), chữ #16181D / #4F5560 / #5C626E,
san hô đậm #B53219 (chữ trắng trên nút), xanh Clear Mic đậm #0A6A93, `ok` #15774A, `warn` #8A5200, `danger`
#C62828. Mọi cặp chữ/nền chính ≥ 4.5:1 ở cả hai palette (test trong `theme.rs`).

| Vai trò | Giá trị | Dùng cho |
|---|---|---|
| `frame` | #0E0F12 | nền cửa sổ, thanh tiêu đề |
| `paper` | #121317 | nền vùng nội dung |
| `card` | #16181D | thẻ, panel, thanh trên cùng |
| `surface` | #1D2026 | control (ô nhập, rãnh đồng hồ, nút phụ) |
| `overlay` | #1F2229 | dialog |
| `veil` | #07080A | màn che sau dialog (72% đục) |
| `line` / `line_strong` | #262A31 / #363B45 | viền thường / viền nhấn |
| `text` | #ECEDEF | chữ chính |
| `text_muted` | #8B909A | chữ phụ, tiêu đề thẻ |
| `text_subtle` | #666B75 | gợi ý rất nhẹ |
| `text_disabled` | #4A4E57 | chữ nút bị khoá |
| `signal` + `on_signal` | #FF6B4A + #1A0B07 | giọng nói: nút chính, slider, chọn |
| `accent_hover` / `accent_pressed` | #FF7F63 / #E85A3B | trạng thái của nút `signal` |
| `signal_wash` | #2A1A16 | nền dịu san hô (chip "Đã chỉnh") |
| `clear` + `on_clear` | #5CC8F5 + #06202B | Clear Mic, hiệu chỉnh, tab Mic |
| `clear_hover` / `clear_pressed` / `clear_wash` | #7AD4F7 / #45B4E0 / #14232C | tương ứng |
| `danger` (+ hover/pressed/wash) | #F2605A | lỗi, xoá |
| `ok` / `warn` | #4FD18B / #F2C14E | đồng hồ mức, cảnh báo (kèm `warn_wash`) |
| `wash` / `wash_strong` | #1D2026 / #272B33 | hover / pressed-đang chọn |
| `fill_disabled` | #1A1C21 | nền control bị khoá |

Mỗi tab một màu slider: Giọng/Soundboard/Thiết bị = san hô, Làm rõ mic = xanh (`theme::tint_sliders`).

## Kích thước

- Khoảng cách bội 4: `S4 S8 S12 S16 S20 S24 S32` (+ `S2` cho khe mảnh).
- Chiều cao control: `H24 H26 H30 H32`; riêng nút chủ đạo bật/tắt đổi giọng `H_HERO` (44).
- Bán kính: `R4` (control ≤ 24 px, đoạn của Segmented), `R8` (control 26-32, hàng, thẻ, banner), `R12`
  (dialog). Góc trong = góc ngoài − padding.
- Cửa sổ mặc định 1120×740, tối thiểu 960×640.

## Chữ theo vai (`Role`, gọi bằng `.text_role(Role::…)`)

| Vai | Kiểu |
|---|---|
| `PageTitle` | 24 semibold (tên preset đang chọn) |
| `DialogTitle` | 15 semibold |
| `CardHeading` | 13 semibold, `text_muted` |
| `Body` | 14 |
| `Caption` | 12, `text_muted` |
| `Mono` | 12 đơn cách (Cascadia Mono trên Windows, Menlo trên Mac): giá trị slider, dB, chip |

Font chính: Inter (OFL, `crates/app/assets/fonts`), có đủ dấu tiếng Việt.

## Đổ bóng và chuyển động

- `elev_float` cho dialog. Không bóng cho thẻ (phân tầng bằng màu + viền).
- Motion: `FAST` 120 ms (công tắc), `BASE` 180 ms (dialog). Đổi tab, chọn preset, kéo slider **không animate**.

## Component (`crates/ui/src/components`)

Tất cả là `RenderOnce`, nhận input tường minh, không biết app.

| Component | Ghi chú |
|---|---|
| `Button` + `ButtonKind` | `Primary` (san hô), `Clear` (xanh), `Secondary`, `Ghost`, `Danger`; icon tuỳ chọn; trạng thái hover/pressed/disabled là màu |
| `Switch`, `SwitchRow` | bọc công tắc gpui-component; hàng nhãn + chú thích + công tắc |
| `Card` | tiêu đề nhỏ, phần tử bên phải tiêu đề, viền màu tuỳ chọn |
| `Segmented` | tab và chọn một trong vài; màu chữ đoạn đang chọn tuỳ chỉnh |
| `RadioList` + `RadioOption` | chọn một (thiết bị, preset, chế độ độ trễ) |
| `Meter` + `db_from_peak` | đồng hồ mức ngang: peak + vạch giữ đỉnh, xanh (< −12 dB) → vàng → đỏ (≥ −3 dB), số dB mono |
| `ParamSlider` | nhãn + giá trị mono + slider; chấm màu khi "đã chỉnh" khác preset gốc |
| `GainBars` | 7 cột gain EQ ±6 dB cho kết quả hiệu chỉnh |
| `Progress` | thanh tiến độ mảnh |
| `Banner` + `BannerKind` | thông báo (Info/Warn/Danger/Clear) có icon, hành động, nút đóng |
| `HotkeyField` | hàng nhãn + ô phím tắt (bấm để ghi, trạng thái Capturing viền san hô, cảnh báo màu `warn`) + nút x xoá |
| `StarToggle` (trong `RadioOption`) | ngôi sao yêu thích cuối dòng: sáng san hô + số thứ tự khi đã chọn, mờ khi chưa; chặn mouse-down để không chọn preset |
| `Chip` + `ChipKind` | nhãn trạng thái nhỏ ("Đã chỉnh", "Độ trễ ~N ms", "Xrun N") |
| `Dialog` + `DialogButtons` | màn che + panel 420/520; nút góc phải "Huỷ" rồi hành động bằng động từ ("Xoá preset"); Esc huỷ, Enter làm |
| `TextField` | ô nhập một dòng |

Dialog chưa có bẫy Tab (Tab quẩn trong dialog) — việc còn lại.

## Copy

Hai ngôn ngữ (Tiếng Việt, English), cùng sentence case. "…" chỉ khi lệnh còn hỏi thêm. Lỗi nói chuyện gì xảy ra và làm gì tiếp theo, màu
`danger` kèm icon. Xoá preset (không hoàn tác được) thì hỏi trước; chọn preset, bật/tắt thì làm ngay.
Không có tên người thật trong giao diện hay preset.
