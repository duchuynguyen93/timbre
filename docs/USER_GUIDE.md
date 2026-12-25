# Hướng dẫn sử dụng Timbre

Đối chiếu với Timbre **0.2.0** (Windows). Timbre đổi giọng mic theo thời gian thực và phát giọng đã đổi
ra một mic ảo để dùng trong Discord, Zalo, game...

## Tải và cài

Vào trang [Releases](https://github.com/duchuynguyen93/timbre/releases/latest):

- `Timbre-x.y.z-setup.exe`: bộ cài, cài cho riêng tài khoản của bạn, không cần quyền quản trị. Có tuỳ
  chọn tạo lối tắt ngoài desktop.
- `Timbre-x.y.z-portable.zip`: giải nén rồi chạy `timbre.exe` (kèm `timbre-cli.exe`).

File chưa được ký số. Nếu Windows SmartScreen cảnh báo, bấm **More info** rồi **Run anyway**.

## Lần chạy đầu: cài mic ảo

Windows không cho app thường tạo thiết bị thu âm, nên Timbre cần **VB-Audio Virtual Cable** (miễn phí,
cài riêng).

Mở tab **Thiết bị**, bấm **Cài mic ảo (VB-Cable)**. Timbre tải gói chính thức của VB-Audio, kiểm tra,
giải nén rồi mở thư mục chứa bộ cài, file `VBCABLE_Setup_x64.exe` được chọn sẵn. Timbre không tự chạy
bộ cài; bạn làm tiếp:

1. Chuột phải vào `VBCABLE_Setup_x64.exe`, chọn **Run as administrator** và đồng ý hộp xin quyền.
2. Trong cửa sổ VB-Audio bấm **Install Driver**.
3. Khởi động lại máy, mở lại Timbre, bấm **Làm mới danh sách** ở tab Thiết bị.

Tự cài cũng được: tải từ <https://vb-audio.com/Cable/>, giải nén, chạy `VBCABLE_Setup_x64.exe` bằng
quyền quản trị, khởi động lại máy rồi bấm **Làm mới danh sách** ở tab Thiết bị.

## Dùng hằng ngày

1. Tab **Thiết bị**: ở **Mic** chọn mic thật của bạn; ở **Đầu ra mic ảo** để **Tự chọn (cáp ảo nếu có)**
   hoặc chọn `CABLE Input`.
2. Tab **Giọng**: chọn một preset ở danh sách bên trái (ví dụ **Nam trầm**). Preset **Giọng gốc** gần
   như không đổi giọng.
3. Bấm nút **Đổi giọng: TẮT** ở thanh trên để bật (nút chuyển thành **Đổi giọng: BẬT**).
4. Trong Discord / Zalo / game, chọn micro **CABLE Output**. Nếu vẫn để mic tai nghe thì mọi người
   nghe giọng gốc.

Khi đang bật, thẻ **Giọng của bạn đang đi** cho biết mic, preset, đầu ra và báo nếu có gì sai.

### Chỉnh và lưu preset

Chỉnh các thanh trượt, rồi bấm **Lưu thành preset của tôi**. **Khôi phục preset** quay về giá trị gốc.
Preset của bạn nằm ở nhóm **Của tôi**, có nút **Xuất…** (ra file `.timbre.json`), **Đổi tên**, **Xoá**.
**Nhập preset…** đọc lại file đã xuất. Cài đặt mic (Clear Mic, lọc ồn, gain) không nằm trong preset.
Bấm ngôi sao cạnh preset để đánh dấu yêu thích (tối đa 9).

### Thu thử

Khi đang bật đổi giọng, bấm **Thu thử 5 giây**, rồi **Nghe gốc** hoặc nghe bản đã đổi. Âm thanh phát ra
tai nghe/loa của bạn, không đi vào mic ảo.

### Tự nghe mình (nghe lại)

Tab **Thiết bị**, bật **Nghe lại giọng đã đổi**. Hãy đeo tai nghe để tránh hú. **Nghe giọng gốc (A/B)**
ở thanh trên để so với giọng thật; khi đang bật thì người khác cũng nghe giọng gốc.

### Làm rõ mic (tab Làm rõ mic)

- **Clear Mic**: cho mic băng hẹp (tai nghe Bluetooth ở chế độ gọi, nhiều tai nghe 2.4 GHz).
- **Lọc ồn**: **Nhẹ (RNNoise, +20 ms)** hoặc **Tốt (AI DeepFilterNet, +45 ms)**.
- **Hiệu chỉnh tự động (đọc 5 giây)**: bật đổi giọng, bấm, nói liên tục khoảng 5 giây; Timbre chỉnh 7
  băng EQ.

### Độ trễ

Tab **Thiết bị** có ba chế độ: **Thấp (~50 ms)** (hạ giọng nam có thể lệch cao độ),
**Cân bằng (~80 ms)** (mặc định, khuyên dùng), **Chất lượng (~140 ms)**. Đây là độ trễ của chuỗi xử lý,
chưa tính thiết bị.

### Soundboard

Tab **Soundboard**, bấm **Thêm clip…**: wav, mp3, ogg, flac; tối đa 30 giây mỗi clip, 32 clip. Clip đi
vào mic ảo, không bị đổi giọng, và chỉ phát khi Đổi giọng đang BẬT. Mỗi clip có âm lượng và phím tắt
riêng. **Phát cả vào tai nghe của tôi** để tự nghe clip. Timbre chỉ lưu đường dẫn tới file, nên đừng
di chuyển hoặc xoá file gốc.

## Khay hệ thống và khởi động cùng Windows

Bấm nút X lần đầu, Timbre hỏi rồi ẩn xuống khay để đổi giọng không bị ngắt. Bấm trái icon khay để mở
lại; bấm phải để có menu **Đổi giọng: Bật/Tắt**, **Preset yêu thích**, **Mở Timbre**, **Thoát**.

Trong tab **Cài đặt**: **Khởi động cùng Windows** (mở thẳng xuống khay), **Tự bật đổi giọng khi khởi
động**, **Đóng cửa sổ là thoát hẳn**, màu giao diện và ngôn ngữ (tiếng Việt / English).

## Phím tắt toàn cục

| Mặc định | Tác dụng |
|---|---|
| Ctrl+Alt+V | bật/tắt đổi giọng |
| Ctrl+Alt+B | nghe giọng gốc (A/B) |
| Ctrl+Alt+1 … 9 | áp preset yêu thích thứ 1 … 9 |
| (chưa gán) | dừng tất cả clip soundboard |
| (chưa gán) | phát từng clip |

Đổi ở tab **Cài đặt** (phím của soundboard đổi ở tab Soundboard): bấm vào ô, giữ Ctrl, Alt hoặc Win
cùng một phím khác; Esc để huỷ. Game mở bằng quyền quản trị có thể chặn phím tắt.

## Dữ liệu và log

| Nội dung | Vị trí |
|---|---|
| Cài đặt, gồm cả danh sách clip và phím tắt | `%APPDATA%\Timbre\settings.json` |
| Preset của bạn | `%APPDATA%\Timbre\presets\` |
| Nhật ký (tự cắt khi quá 1 MB) | `%LOCALAPPDATA%\Timbre\timbre.log` |

## Cập nhật

Mỗi ngày Timbre hỏi GitHub một lần xem có bản mới (tắt ở **Cài đặt** → **Tự kiểm tra bản mới**;
**Kiểm tra ngay** để hỏi luôn). Khi có bản mới, bấm **Cập nhật**: Timbre tải bộ cài, kiểm SHA-256,
tự đóng, cài và mở lại. **Bỏ qua bản này** để không nhắc bản đó nữa. Với bản portable, nút **Cập nhật**
chỉ mở trang tải: lấy file `portable.zip` mới, thoát Timbre rồi giải nén đè lên bản cũ.

## Gỡ cài đặt

1. Thoát Timbre từ icon khay (**Thoát**). Nếu quên, trình gỡ sẽ nhắc.
2. Gỡ Timbre trong Settings → Apps của Windows. Trình gỡ xoá luôn lối tắt **Khởi động cùng Windows**.

Với bản portable, tắt **Khởi động cùng Windows** trước khi xoá thư mục; nếu đã xoá rồi thì mở
`shell:startup` (Win+R) và xoá `Timbre.lnk`.

Thư mục `%APPDATA%\Timbre` và `%LOCALAPPDATA%\Timbre` được giữ lại; xoá tay nếu không cần. VB-Cable là
phần mềm riêng, Timbre không gỡ kèm: chuột phải `VBCABLE_Setup_x64.exe`, chọn **Run as
administrator**, bấm **Remove Driver** rồi khởi động lại máy. File này nằm ở
`%LOCALAPPDATA%\Timbre\vbcable\Pack46\` nếu bạn đã cài qua Timbre, hoặc tải lại từ
<https://vb-audio.com/Cable/>.

## Sự cố thường gặp

**Không thấy CABLE Output / "Chưa thấy mic ảo".** Kiểm tra đã bấm **Install Driver** trong bộ cài
VB-Audio chưa, khởi động lại máy, rồi bấm **Làm mới danh sách** ở tab Thiết bị.

**Người khác vẫn nghe giọng thật.** Trong Discord/Zalo/game phải chọn micro **CABLE Output**; đầu ra
của Timbre phải là `CABLE Input`; Đổi giọng phải đang BẬT; tắt **Nghe giọng gốc (A/B)**; preset không
phải **Giọng gốc**.

**Không có tiếng vào.** Kiểm tra mic có bị tắt tiếng không, và ở tab Thiết bị đừng chọn chính mic ảo
làm mic vào.

**Giọng nghe nghẹn, như dưới nước.** Tắt bớt lớp lọc ồn chồng nhau (phần mềm hãng tai nghe,
Krisp/khử vọng của Discord, Audio enhancements của Windows), chỉ dùng bộ lọc của Timbre. Với mic băng
hẹp, bật **Clear Mic**; Clear Mic không khôi phục được thông tin đã mất.

**Hiện "Máy hơi yếu cho bộ lọc Tốt".** Chuyển **Lọc ồn** sang **Nhẹ**.

**Phím tắt không chạy.** Ô phím tắt báo nếu tổ hợp đang bị chương trình khác dùng: chọn tổ hợp khác.
Game chạy quyền quản trị cũng có thể chặn.

**Cập nhật bị lỗi.** Bấm **Thử lại**, hoặc **Mở trang tải** để cài thủ công.

**Không bật được đổi giọng.** Thử lại sau vài giây; nếu vẫn lỗi, xem
`%LOCALAPPDATA%\Timbre\timbre.log`.

**Bộ cài báo Timbre đang chạy.** Thoát từ icon khay (bấm phải → **Thoát**), rồi bấm **Retry**.
