# Timbre đổi gì trên máy bạn

Mặc định: **không đổi gì ở hệ thống.** Timbre không cài driver, không sửa registry, không đổi thiết bị âm thanh
mặc định của Windows, không chạy lúc khởi động máy, không cần quyền quản trị. Ngoại lệ duy nhất là nút
"Cài mic ảo (VB-Cable)", chỉ chạy khi bạn bấm (xem mục Mic ảo).

## Timbre ghi ở đâu

| Nơi | Nội dung |
|---|---|
| `%APPDATA%\Timbre\settings.json` | thiết bị đã chọn (theo tên), chế độ độ trễ, preset đang chọn, thông số giọng, cài đặt mic (gain, lọc ồn, Clear Mic), kích thước cửa sổ |
| `%APPDATA%\Timbre\presets\*.json` | preset của riêng bạn (mỗi preset một file) |
| `%LOCALAPPDATA%\Timbre\timbre.log` | log chẩn đoán (tự cắt khi quá 1 MB) |
| `%LOCALAPPDATA%\Timbre\vbcable\` | chỉ có khi bạn bấm "Cài mic ảo": `Pack46.zip` đã tải và thư mục `Pack46\` giải nén từ đó (bộ cài gốc của VB-Audio + driver) |

(Trên macOS khi dev: `~/Library/Application Support/Timbre`.)

File được ghi nguyên tử (ghi tạm rồi đổi tên); file hỏng bị bỏ qua và dùng mặc định.

## Mic ảo

Timbre **không** tạo thiết bị âm thanh. Để đưa giọng vào Discord/Zalo/game, nó phát ra **VB-Audio Virtual
Cable**. Nếu máy Windows chưa có, tab Thiết bị có nút **Cài mic ảo (VB-Cable)**. Chỉ khi bạn bấm nút đó, Timbre:

1. Tải gói chính thức `VBCABLE_Driver_Pack46.zip` từ `download.vb-audio.com` (khoảng 1.3 MB, tối đa 8 MB).
2. Kiểm kích thước và SHA-256 với giá trị đã ghim trong mã nguồn; không khớp thì xoá file và không chạy gì.
3. Giải nén đủ mọi file vào `%LOCALAPPDATA%\Timbre\vbcable\Pack46\`.
4. Mở **bộ cài gốc của VB-Audio** (`VBCABLE_Setup_x64.exe`) với quyền quản trị: Windows hiện hộp UAC, **không
   truyền tham số nào**, Timbre không chờ và không cài im lặng. Bạn tự bấm **Install Driver** trong cửa sổ của
   VB-Audio, rồi khởi động lại máy.

Timbre không đóng gói VB-Cable trong bộ cài Timbre. Mọi thao tác tải/cài đều nằm trong lần bấm đó; Timbre không
tự tải lại hay tự cập nhật.

**Gỡ VB-Cable**: chạy lại `VBCABLE_Setup_x64.exe` (trong thư mục `vbcable\Pack46\` ở trên, hoặc từ gói tải về
trên trang VB-Audio) > **Remove Driver**, rồi khởi động lại máy. Thư mục `%LOCALAPPDATA%\Timbre\vbcable\` xoá
tay được bất cứ lúc nào (sau khi gỡ driver nếu bạn còn cần bộ cài để gỡ).

## Quyền

- **Micro**: cần khi bật "Đổi giọng". Windows có thể hỏi/chặn ở Cài đặt > Quyền riêng tư > Micro.
- **Mạng**: Timbre không tự kết nối mạng. Chỉ nút "Cài mic ảo (VB-Cable)" mới tải (một file từ
  `download.vb-audio.com`); nút "Mở trang tải VB-Cable" chỉ mở trình duyệt tới https://vb-audio.com/Cable/.
- **Quyền quản trị**: chỉ cho bộ cài của VB-Audio, qua hộp UAC của Windows, khi bạn bấm cài. Timbre tự nó vẫn
  chạy quyền thường.

## Gỡ Timbre

Gỡ chương trình (trình cài đặt) rồi, nếu muốn xoá sạch, xoá các thư mục `Timbre` ở trên. Gỡ VB-Cable riêng như mục Mic ảo (Timbre gỡ không kèm gỡ driver).
