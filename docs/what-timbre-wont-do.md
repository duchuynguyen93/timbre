# Những việc Timbre sẽ không làm

## Preset hay clone giọng của một người thật

Không có preset mang tên hay nhái giọng người thật (diễn viên, người nổi tiếng, người quen). Lý do kỹ thuật:
DSP (cao độ, formant, EQ) không tạo ra được giọng của một người cụ thể; muốn vậy phải huấn luyện mô hình AI trên
giọng người đó. Lý do đạo đức/pháp lý: làm vậy khi chưa có đồng ý của họ có thể dùng để lừa đảo hoặc mạo danh.
Timbre đổi **chất giọng** (nam/nữ, trẻ/già, hiệu ứng), và để bạn lưu preset của chính bạn.

## Tự viết driver mic ảo

Ứng dụng người dùng không tạo được thiết bị thu âm trên Windows; cần driver kernel có chữ ký số. Timbre dùng
**VB-Audio Virtual Cable** thay thế (bạn tự cài). Trên macOS tương đương là BlackHole.

## Tự nâng quyền quản trị

Timbre chạy bằng quyền người dùng thường. Việc cần quyền quản trị (cài VB-Cable) bạn làm ngoài Timbre, từng
bước, theo hướng dẫn trong tab Thiết bị.

## Khôi phục băng thông bị mất của mic Bluetooth

Mic Bluetooth ở chế độ Hands-Free chỉ gửi 8/16 kHz; thông tin trên 4/8 kHz đã mất, phần mềm không khôi phục
được. Clear Mic chỉ làm giọng **rõ hơn hẳn** (bớt nghẹn mũi, tổng hợp lại dải cao, lọc ồn), không phải trả lại
chất lượng gốc. Tai nghe dùng dongle 2.4 GHz riêng hoặc LE Audio không gặp vấn đề này.

## Gửi âm thanh ra ngoài máy

Giọng của bạn được xử lý hoàn toàn trên máy; Timbre không tải âm thanh lên đâu cả.
