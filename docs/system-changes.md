# Timbre đổi gì trên máy bạn

Mặc định: **không đổi gì ở hệ thống.** Timbre không cài driver, không sửa registry, không đổi thiết bị âm thanh
mặc định của Windows, không cần quyền quản trị. Hai việc chỉ xảy ra khi bạn chủ động: nút "Cài mic ảo
(VB-Cable)" (xem mục Mic ảo) và tuỳ chọn "Khởi động cùng Windows", **tắt sẵn** (xem mục Chạy nền). Khi đang
chạy, Timbre có icon ở khay hệ thống và đăng ký phím tắt toàn cục (xem mục Chạy nền). Một việc **bật sẵn**: hỏi
GitHub xem có bản mới không (xem mục Kiểm tra bản mới; tắt được trong tab Cài đặt). Có bản mới thì Timbre
**chỉ tải và cài khi bạn bấm "Cập nhật"**.

## Timbre ghi ở đâu

| Nơi | Nội dung |
|---|---|
| `%APPDATA%\Timbre\settings.json` | ngôn ngữ và chế độ màu giao diện, tuỳ chọn kiểm tra bản mới (+ bản đã bỏ qua), thiết bị đã chọn (theo tên), chế độ độ trễ, preset đang chọn, thông số giọng, cài đặt mic (gain, lọc ồn, Clear Mic), kích thước cửa sổ, phím tắt, danh sách preset yêu thích, tuỳ chọn chạy nền (đóng cửa sổ là thoát, tự bật đổi giọng, đã báo về khay chưa, lần trước bật hay tắt) |
| `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup\Timbre.lnk` | chỉ có khi bạn bật "Khởi động cùng Windows": shortcut trỏ tới `Timbre.exe --background` |
| `%APPDATA%\Timbre\presets\*.json` | preset của riêng bạn (mỗi preset một file) |
| `%LOCALAPPDATA%\Timbre\timbre.log` | log chẩn đoán (tự cắt khi quá 1 MB) |
| `%LOCALAPPDATA%\Timbre\update\` | chỉ có khi bạn bấm "Cập nhật": bộ cài `Timbre-x.y.z-setup.exe` đã tải (xoá sạch ở lần cập nhật sau) |
| `%LOCALAPPDATA%\Timbre\vbcable\` | chỉ có khi bạn bấm "Cài mic ảo": `Pack46.zip` đã tải và thư mục `Pack46\` giải nén từ đó (bộ cài gốc của VB-Audio + driver) |

(Trên macOS khi dev: `~/Library/Application Support/Timbre`.)

File được ghi nguyên tử (ghi tạm rồi đổi tên); file hỏng bị bỏ qua và dùng mặc định.

## Mic ảo

Timbre **không** tạo thiết bị âm thanh. Để đưa giọng vào Discord/Zalo/game, nó phát ra **VB-Audio Virtual
Cable**. Nếu máy Windows chưa có, tab Thiết bị có nút **Cài mic ảo (VB-Cable)**. Chỉ khi bạn bấm nút đó, Timbre:

1. Tải gói chính thức `VBCABLE_Driver_Pack46.zip` từ `download.vb-audio.com` (khoảng 1.3 MB, tối đa 8 MB).
2. Kiểm kích thước và SHA-256 với giá trị đã ghim trong mã nguồn; không khớp thì xoá file và dừng, không giải nén.
3. Giải nén đủ mọi file vào `%LOCALAPPDATA%\Timbre\vbcable\Pack46\`.
4. Mở Explorer với **bộ cài gốc của VB-Audio** (`VBCABLE_Setup_x64.exe`) được chọn sẵn. Timbre **không chạy bộ
   cài** và không xin quyền admin. Bạn tự chuột phải file đó > **Run as administrator**, bấm **Install Driver**
   trong cửa sổ của VB-Audio, khởi động lại máy rồi bấm **Làm mới danh sách** ở tab Thiết bị.

Timbre không đóng gói VB-Cable trong bộ cài Timbre. Timbre chỉ tải và giải nén gói khi bạn bấm nút đó; việc cài
driver do bạn tự làm.

**Gỡ VB-Cable**: tải lại gói từ https://vb-audio.com/Cable/, giải nén, chuột phải `VBCABLE_Setup_x64.exe` >
**Run as administrator** > **Remove Driver**, rồi khởi động lại máy. Thư mục `%LOCALAPPDATA%\Timbre\vbcable\`
xoá tay được bất cứ lúc nào.

## Chạy nền, khay, phím tắt, khởi động cùng Windows

- **Khay hệ thống**: Timbre có icon ở khay (Windows) hoặc thanh menu (macOS khi dev). Bấm nút X trên cửa sổ chỉ
  **ẩn** Timbre xuống khay, engine vẫn chạy; lần đầu có hộp thoại báo một lần. Thoát hẳn: menu khay > Thoát, hoặc
  bật "Đóng cửa sổ là thoát hẳn" trong tab Cài đặt. Không có icon khay thì nút X đóng thật.
- **Phím tắt toàn cục**: mặc định Ctrl+Alt+V (bật/tắt đổi giọng), Ctrl+Alt+B (nghe giọng gốc A/B), Ctrl+Alt+1..9
  (preset yêu thích thứ n; chỉ chiếm phím khi đã có preset thứ n). Đăng ký trong tiến trình Timbre bằng API chuẩn
  của hệ điều hành (`RegisterHotKey` trên Windows), không hook bàn phím, không đọc phím nào khác; đổi hoặc xoá được
  trong tab Cài đặt. Đóng Timbre là phím tắt tự nhả.
- **Khởi động cùng Windows** (tắt sẵn): bật thì Timbre tạo shortcut `Timbre.lnk` trong thư mục Startup của riêng
  bạn (không cần quyền quản trị, không sửa registry), chạy `Timbre.exe --background` để mở thẳng xuống khay. Tắt
  tuỳ chọn thì xoá shortcut. Mỗi lần mở với tuỳ chọn này, Timbre ghi lại shortcut để trỏ đúng nếu bạn dời chương
  trình. Gỡ cài đặt Timbre thì trình gỡ xoá luôn shortcut. Gỡ tay (ví dụ bản portable): xoá file shortcut ở trên
  (hoặc tắt trong Cài đặt Windows > Ứng dụng > Khởi động).
- **Tự bật đổi giọng khi khởi động** (tắt sẵn): nhớ lần trước bạn để BẬT hay TẮT và bật lại khi mở Timbre. Nếu
  thiết bị chưa sẵn lúc đó, Timbre hiện "Đang chờ thiết bị…" và tự bật khi thiết bị có mặt.
- **Một phiên duy nhất**: mở Timbre lần hai thì phiên đang chạy hiện cửa sổ lên rồi phiên mới thoát. Dùng một
  mutex và một event có tên (`Local\Timbre.*`) trong phiên đăng nhập của bạn; không mở cổng mạng, không ghi file.
- **Tự nối lại**: khi mic/tai nghe bị rút lúc đang BẬT, Timbre dò danh sách thiết bị mỗi 2 giây (chỉ liệt kê thiết
  bị, không mở mic) và tự dựng lại khi thiết bị đã chọn có mặt trở lại.

## Kiểm tra bản mới (gọi GitHub)

Tuỳ chọn **"Tự kiểm tra bản mới"** (tab Cài đặt, **bật sẵn**, tắt được) cho Timbre hỏi GitHub xem có bản phát hành
mới không: sau khoảng 10 giây kể từ lúc mở app, rồi mỗi 24 giờ khi app còn chạy; nút **"Kiểm tra ngay"** hỏi một
lần theo yêu cầu (kể cả khi tuỳ chọn tắt).

- Một yêu cầu `GET https://api.github.com/repos/duchuynguyen93/timbre/releases/latest`, header `User-Agent:
  Timbre/<phiên bản>`, chờ tối đa 10 giây. Không gửi gì ngoài phiên bản Timbre trong User-Agent; không có định danh,
  cookie hay dữ liệu giọng nói. (GitHub vẫn thấy địa chỉ IP như mọi yêu cầu web.)
- Có bản mới hơn (so x.y.z, bỏ bản nháp và tiền phát hành) thì hiện banner **"Có Timbre <phiên bản>"** với nút
  "Cập nhật" và "Bỏ qua bản này" (nhớ trong `settings.json`). Việc kiểm tra **chỉ hỏi**, không tải gì. Chưa có
  release nào (GitHub trả 404) coi như không có bản mới.
- Tắt tuỳ chọn thì Timbre không tự kết nối mạng như trước.

## Cập nhật bằng một nút (chỉ khi bạn bấm "Cập nhật")

Chỉ khi bạn bấm **Cập nhật** (banner hoặc tab Cài đặt), Timbre:

1. Tải `Timbre-x.y.z-setup.exe` từ đúng link `https://github.com/duchuynguyen93/timbre/releases/download/...`
   (GitHub chuyển tiếp sang máy chủ file của họ), tối đa 100 MB và không quá dung lượng release công bố, có thanh
   tiến độ và nút Huỷ. File nằm ở `%LOCALAPPDATA%\Timbre\update\` (các lần tải cũ bị xoá trước).
2. Kiểm SHA-256 với mã GitHub công bố trong chính release (`digest` của file); không khớp thì xoá file và không
   chạy gì. Kiểm lại một lần nữa ngay trước khi chạy.
3. Chạy bộ cài với `/SILENT /SUPPRESSMSGBOXES /NORESTART`, **không nâng quyền** (bộ cài per-user), rồi lưu cài đặt
   và thoát hẳn. Bộ cài chờ Timbre thoát (tối đa 20 giây), ghi đè và mở lại Timbre.

Release thiếu bộ cài hoặc thiếu mã kiểm thì nút chỉ mở trang tải. Bản portable (không có `unins000.exe` cạnh
exe) cũng chỉ mở trang tải kèm thông báo, không tải và không chạy bộ cài. Bộ cài chưa ký số nên SmartScreen có thể cảnh
báo ở lần cài đầu. Timbre không bao giờ tự tải hay tự cài khi bạn chưa bấm.

## Xuất/nhập preset

"Xuất…" ghi preset đang chọn của bạn ra file `.timbre.json` ở nơi bạn chọn qua hộp thoại lưu file; "Nhập preset…"
đọc các file bạn chọn (từ chối file lớn hơn 64 KB hoặc sai định dạng) và ghi vào `%APPDATA%\Timbre\presets\`. Chỉ
đọc/ghi đúng các file bạn chọn.

## Quyền

- **Micro**: cần khi bật "Đổi giọng". Windows có thể hỏi/chặn ở Cài đặt > Quyền riêng tư > Micro.
- **Mạng**: Timbre chỉ tự kết nối mạng khi tuỳ chọn "Tự kiểm tra bản mới" bật (một yêu cầu hỏi GitHub, xem mục trên; tắt được). Ngoài ra chỉ hai nút mới tải: "Cài mic ảo (VB-Cable)" (một file từ
  `download.vb-audio.com`) và "Cập nhật" (bộ cài từ GitHub Releases); nút "Mở trang tải VB-Cable" chỉ mở trình duyệt tới https://vb-audio.com/Cable/.
- **Quyền quản trị**: Timbre chạy quyền thường và không bao giờ xin quyền admin. Chỉ bộ cài VB-Audio cần quyền
  đó, khi bạn tự chạy nó bằng **Run as administrator**.

## Gỡ Timbre

Thoát Timbre từ icon khay (nếu quên, trình gỡ sẽ nhắc), rồi gỡ chương trình (trình cài đặt); trình gỡ xoá luôn
shortcut **Khởi động cùng Windows**. Với bản portable, tắt tuỳ chọn đó trước khi xoá thư mục. Nếu muốn xoá sạch,
xoá các thư mục `Timbre` ở trên. Gỡ VB-Cable riêng như mục Mic ảo (Timbre gỡ không kèm gỡ driver).
