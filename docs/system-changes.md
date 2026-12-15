# Timbre đổi gì trên máy bạn

Mặc định: **không đổi gì ở hệ thống.** Timbre không cài driver, không sửa registry, không đổi thiết bị âm thanh
mặc định của Windows, không chạy lúc khởi động máy, không cần quyền quản trị.

## Timbre ghi ở đâu

| Nơi | Nội dung |
|---|---|
| `%APPDATA%\Timbre\settings.json` | thiết bị đã chọn (theo tên), chế độ độ trễ, preset đang chọn, thông số giọng, cài đặt mic (gain, lọc ồn, Clear Mic), kích thước cửa sổ |
| `%APPDATA%\Timbre\presets\*.json` | preset của riêng bạn (mỗi preset một file) |
| `%LOCALAPPDATA%\Timbre\timbre.log` | log chẩn đoán (tự cắt khi quá 1 MB) |

(Trên macOS khi dev: `~/Library/Application Support/Timbre`.)

File được ghi nguyên tử (ghi tạm rồi đổi tên); file hỏng bị bỏ qua và dùng mặc định.

## Mic ảo

Timbre **không** tạo thiết bị âm thanh. Để đưa giọng vào Discord/Zalo/game, nó phát ra **VB-Audio Virtual
Cable** nếu bạn đã cài. VB-Cable do bạn tự cài (cần quyền quản trị, theo hướng dẫn của VB-Audio) và tự gỡ (Cài
đặt > Ứng dụng, hoặc `VBCABLE_Setup_x64.exe` > Remove). Timbre không đóng gói và không cài VB-Cable.

## Quyền

- **Micro**: cần khi bật "Đổi giọng". Windows có thể hỏi/chặn ở Cài đặt > Quyền riêng tư > Micro.
- **Mạng**: Timbre không tự kết nối mạng. Nút "Mở trang tải VB-Cable" chỉ mở trình duyệt tới
  https://vb-audio.com/Cable/.

## Gỡ Timbre

Gỡ chương trình (trình cài đặt) rồi, nếu muốn xoá sạch, xoá hai thư mục `Timbre` ở trên.
