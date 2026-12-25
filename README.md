# Timbre

**[Tải về bản mới nhất](https://github.com/duchuynguyen93/timbre/releases/latest)** (`Timbre-x.y.z-setup.exe`)

**[Hướng dẫn sử dụng](docs/USER_GUIDE.md)**

1. Tải `Timbre-x.y.z-setup.exe` ở trang trên rồi chạy. Bộ cài không cần quyền quản trị.
2. Windows SmartScreen có thể cảnh báo vì file chưa ký số: bấm **More info** rồi **Run anyway**.
3. Từ các lần sau, khi có bản mới Timbre hiện banner: bấm **Cập nhật** là xong (tự tải, kiểm SHA-256, cài và mở lại). Bản portable thì nút **Cập nhật** chỉ mở trang Releases để bạn tải `portable.zip` mới.

![Timbre chạy trên Windows (ảnh chụp tự động từ CI)](docs/screenshots/windows/voice.png)

Timbre là app đổi giọng mic thời gian thực cho Windows (viết bằng Rust, giao diện GPUI). Giọng đã xử lý được phát ra một mic ảo để dùng trong Discord, Zalo, game...

## Tính năng

- Preset giọng (nam, nữ, bé gái, bé trai, cụ ông, cụ bà, cao, trầm...), mọi thông số chỉnh được và lưu thành preset riêng.
- Preset phong cách (kể chuyện đêm khuya, phát thanh viên, bình luận viên) và hiệu ứng (robot, quái vật, bộ đàm, trong hang...).
- **Clear Mic**: làm rõ tiếng mic băng hẹp (tai nghe Bluetooth ở chế độ gọi, và nhiều tai nghe 2.4 GHz cũng chỉ truyền mic 16 kHz).
- Lọc ồn chọn được: Nhẹ (RNNoise, +20 ms) hoặc Tốt (AI DeepFilterNet, +45 ms).
- **Thu thử 5 giây** rồi nghe lại bản gốc / bản đã đổi ngay trong app (ra tai nghe, không vào mic ảo).
- **Soundboard**: thêm clip wav/mp3/ogg/flac (tối đa 30 giây, 32 clip), phím tắt từng clip, âm lượng riêng; clip chạy sau bộ đổi giọng nên không bị đổi giọng.
- Nghe lại giọng của mình qua tai nghe, có nút A/B so với giọng gốc.

Không có preset nhái giọng người thật. DSP (cao độ, formant, EQ) không tạo được giọng của một người cụ thể; muốn vậy phải huấn luyện model AI trên giọng người đó, và Timbre không làm việc này.

## Dùng với Discord / Zalo / game

Windows không cho app thường tạo thiết bị thu âm, nên Timbre phát giọng ra **VB-Audio Virtual Cable**:

1. Cài VB-Cable (miễn phí): trong Timbre, tab **Thiết bị** > **Cài mic ảo (VB-Cable)**. Timbre tải gói chính thức
   của VB-Audio, kiểm SHA-256, giải nén rồi mở thư mục chứa bộ cài với `VBCABLE_Setup_x64.exe` được chọn sẵn.
   Timbre không tự chạy bộ cài: bạn chuột phải file đó > **Run as administrator** > **Install Driver**, khởi động
   lại máy rồi bấm **Làm mới danh sách**. Hoặc tự cài từ https://vb-audio.com/Cable/.
2. Trong Timbre, chọn đầu ra là "CABLE Input".
3. Trong Discord / Zalo / game, chọn mic là **"CABLE Output"**.

Timbre không đóng gói VB-Cable và không cài im lặng (điều khoản VB-Cable). VB-CABLE là donationware của VB-Audio.

## Vì sao mic không dây nghe nghẹn

1. **Mic bị nén băng hẹp.** Bluetooth ở chế độ gọi (HFP) chỉ truyền mic 8 kHz (băng thông ~4 kHz) hoặc 16 kHz (~8 kHz), và nhiều tai nghe 2.4 GHz cũng chỉ truyền mic 16 kHz. Mất dải trên 4 kHz là mất phụ âm s/x/ch/th và độ "thoáng". Tai nghe như Corsair HS80 không bị vì mic 96 kHz qua Slipstream. Cách kiểm: Windows Sound > Recording > Properties > Advanced > Default Format.
2. **Nhiều lớp lọc ồn chồng nhau** (phần mềm hãng, Krisp/khử vọng của Discord, Audio enhancements của Windows) làm giọng như dưới nước: tắt bớt, chỉ dùng bộ lọc ồn của Timbre.
3. **Vị trí mic**: ngang khoé miệng, cách khoảng 2-3 đốt ngón tay.

Clear Mic làm được: giảm cộng hưởng mũi, tổng hợp lại dải cao (bandwidth extension) và lọc ồn, nghe rõ hơn hẳn. Clear Mic không làm được: khôi phục thông tin đã mất; kết quả vẫn không bằng mic thật băng rộng. Tab "Làm rõ mic" tự gợi ý khi thấy mic băng hẹp (kể cả receiver 2.4 GHz báo 48 kHz nhưng bên trong đã nén).

## Độ trễ

Chuỗi xử lý có 3 chế độ, cộng thêm độ trễ của thiết bị:

| Chế độ | Chuỗi xử lý | Ghi chú |
|---|---|---|
| Thấp | ~50 ms | có thể lệch cao độ khi hạ giọng nam |
| Cân bằng | ~80 ms | mặc định |
| Chất lượng | ~140 ms | |

Xem số đo thật bằng `timbre-cli latency` và `timbre-cli live`.

## Build từ nguồn

```
cargo run -p timbre
```

Cần Rust (xem `rust-toolchain.toml`). Trên Windows exe link CRT tĩnh, không cần VC++ Redistributable.

## CLI

```
timbre-cli presets                                    # liệt kê preset
say -v Linh --data-format=LEI16@48000 -o samples/linh.wav "Xin chào, đây là giọng thử của Timbre. Sáng sớm xe xích lô chở sách sử."   # macOS: tạo mẫu thử
timbre-cli render-all samples/linh.wav samples/out    # render mọi preset ra thư mục
timbre-cli render in.wav out.wav --preset female --clear
timbre-cli latency
timbre-cli devices                                    # thiết bị vào/ra
timbre-cli live --preset female --output "CABLE Input" --monitor "<tai nghe>" --clear --record out.wav
```

`live` in mỗi giây một dòng số liệu (mức vào/ra, rate, fill, xrun, dropped, độ trễ ước tính, tần số cắt dò được). Dừng bằng Ctrl+C hoặc `--seconds N`.

## Ghi công

- [Signalsmith Stretch](https://github.com/Signalsmith-Audio/signalsmith-stretch) (MIT): đổi cao độ / formant.
- [nnnoiseless](https://github.com/jneem/nnnoiseless) / RNNoise (BSD-3-Clause): lọc ồn.
- gpui-kit (Apache-2.0): giao diện.

Giấy phép: MIT.
