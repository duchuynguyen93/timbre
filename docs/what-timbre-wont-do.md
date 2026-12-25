# Những việc Timbre sẽ không làm

## Preset hay clone giọng của một người thật

Không có preset mang tên hay nhái giọng người thật (diễn viên, người nổi tiếng, người quen). Lý do kỹ thuật:
DSP (cao độ, formant, EQ) không tạo ra được giọng của một người cụ thể; muốn vậy phải huấn luyện mô hình AI trên
giọng người đó. Lý do đạo đức/pháp lý: làm vậy khi chưa có đồng ý của họ có thể dùng để lừa đảo hoặc mạo danh.
Timbre đổi **chất giọng** (nam/nữ, trẻ/già, hiệu ứng), và để bạn lưu preset của chính bạn.

## Tự viết driver mic ảo

Ứng dụng người dùng không tạo được thiết bị thu âm trên Windows; cần driver kernel có chữ ký số. Timbre dùng
**VB-Audio Virtual Cable** thay thế. Trên macOS tương đương là BlackHole.

## Cài VB-Cable im lặng, hoặc đóng gói VB-Cable vào bộ cài Timbre

Nút "Cài mic ảo (VB-Cable)" chỉ tải gói chính thức của VB-Audio, kiểm SHA-256, giải nén rồi **mở thư mục chứa bộ
cài gốc của họ**; bạn tự chạy bộ cài và bấm Install Driver. Timbre không chạy bộ cài, không truyền cờ cài im lặng
(`-i`, `-h`...), không tự bấm thay bạn.
Điều khoản VB-Cable cấm tích hợp nó vào quy trình cài của phần mềm khác khi chưa được tác giả đồng ý, nên Timbre
cũng không nhét VB-Cable vào bộ cài Timbre. VB-CABLE là donationware: dùng thấy hữu ích thì ủng hộ VB-Audio.

## Xin hay tự nâng quyền quản trị

Timbre chạy bằng quyền người dùng thường và không bao giờ xin quyền admin, kể cả để cài VB-Cable. Việc cần quyền
quản trị (cài hoặc gỡ driver VB-Cable) do bạn tự làm: chuột phải bộ cài của VB-Audio > **Run as administrator**.

## Tự cập nhật khi bạn chưa bấm

Timbre kiểm tra bản mới tự động (tắt được) nhưng **không bao giờ tự tải hay tự cài**. Chỉ khi bạn bấm "Cập nhật"
nó mới tải bộ cài, kiểm SHA-256 do GitHub công bố rồi chạy (bản portable thì chỉ mở trang tải). Không có dịch vụ nền, không có tác vụ lên lịch, không
cập nhật khi app đang tắt.

## Khôi phục băng thông bị mất của mic băng hẹp

Mic băng hẹp (Bluetooth ở chế độ Hands-Free gửi 8/16 kHz; nhiều tai nghe 2.4 GHz cũng chỉ gửi mic 16 kHz): thông tin trên 4/8 kHz đã mất, phần mềm không khôi phục
được. Clear Mic chỉ làm giọng **rõ hơn hẳn** (bớt nghẹn mũi, tổng hợp lại dải cao, lọc ồn), không phải trả lại
chất lượng gốc. Tai nghe có mic băng rộng thật (như Corsair HS80, mic 96 kHz qua Slipstream) hoặc LE Audio không gặp vấn đề này.

## Gửi âm thanh ra ngoài máy

Giọng của bạn được xử lý hoàn toàn trên máy; Timbre không tải âm thanh lên đâu cả.
