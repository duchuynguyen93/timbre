# timbre-vc — spike đổi giọng AI (RVC v2) qua onnxruntime

**Trạng thái: spike có cổng đo, CHƯA gắn vào app.** Crate độc lập, không crate nào khác phụ thuộc vào nó.

## Ràng buộc sản phẩm (đã chốt, xem `docs/what-timbre-wont-do.md`)

- App **không kèm model giọng nào** và **không có kho tải model cộng đồng**.
- Người dùng tự nhập `.onnx` giọng của **chính mình** hoặc giọng của người **đã đồng ý**; lúc nhập có hộp xác
  nhận "đây là giọng của tôi / tôi có sự đồng ý của chủ giọng".
- Không nhái người thật. Không preset mang tên người thật.
- Chỉ ContentVec + RMVPE (model đặc trưng, không chứa danh tính giọng) mới được tải tự động, ghim SHA-256.

## Đường ống

```
mic 48k → resample 16k → ContentVec(unit12, 768, ~50 Hz) → nhân đôi 100 Hz ┐
                       → RMVPE (mel→salience→f0) → dịch bán cung → coarse ┼→ generator RVC → 40/48k
                                                                            │      → resample 48k → SOLA → ra
```

Mỗi khối: cửa sổ = ngữ cảnh trái + khối + crossfade + search (+ lookahead phải tuỳ chọn), làm tròn lên bội 20 ms,
kích thước tensor cố định theo cấu hình. SOLA lấy đoạn `[khối + xfade + search]` cuối cửa sổ, tìm độ lệch khớp pha rồi crossfade.

## API

```rust
let mut vc = VcEngine::load(&content_onnx, &rmvpe_onnx, &voice_onnx, VcOptions { block_ms: 160, ..Default::default() })?;
vc.push(&mic_48k);                 // callback audio: không khoá, không cấp phát
let n = vc.pull(&mut out_48k);     // trả số mẫu có thật; tự điền 0 phần thiếu
vc.latency_samples();              // thuật toán: khối + lookahead + xfade + search (mẫu 48k), CHƯA gồm thời gian tính
vc.set_pitch(2.0);                 // bán cung, hiệu lực từ khối sau
vc.counters();                     // blocks / dropped_in / underrun / max_block_us
```

`VcOptions`: `block_ms`, `left_ctx_ms`, `right_ctx_ms`, `xfade_ms`, `search_ms`, `voice_sr` (40000|48000),
`speaker_id`, `intra_threads`, `f0` (`Rmvpe`|`Yin`), `provider` (`Cpu`; feature `coreml` / `directml`).

Model giọng phải là bản export RVC **có f0** với 6 input (`feats,p_len,pitch,pitchf,sid,rnd`, gán theo tên, dự phòng theo thứ tự).

## Model tải về (ghim hash)

| Model | Nguồn | Giấy phép | SHA-256 | Dung lượng |
|---|---|---|---|---|
| RMVPE | `lj1995/VoiceConversionWebUI/rmvpe.onnx` (HuggingFace, repo chính thức RVC) | MIT (thẻ repo) | `5370e71a…3660fd` | 361 688 443 B |
| ContentVec 768 (output `unit12`) | `wok000/weights_gpl/content-vec/contentvec-f.onnx` | **GPL-3.0** (README repo: "có thể xin giấy phép khác bằng hợp đồng với tác giả") | `4b31ed3d…3156db` | 378 550 151 B |

`scripts/fetch_models.sh <dir>` tải + kiểm hash. **Vấn đề giấy phép chưa giải:** ContentVec gốc là MIT nhưng bản
ONNX duy nhất tìm được có giấy phép rõ ràng lại gắn GPL-3.0 (bản `Yasuo414/ContentVec-ONNX` không ghi giấy phép → không dùng).
Dùng để đo thì ổn; trước khi phát hành phải chọn: (a) tự export ONNX từ `lengyue233/content-vec-best` (MIT) bằng
PyTorch trên máy dev rồi tự host, (b) xin giấy phép khác từ w-okada, (c) chấp nhận GPL cho phần tải về (không link vào exe).

## Generator GIẢ (chỉ để đo)

`scripts/make_fake_voice.py <dir>` (python `onnx` + `numpy`, không torch) dựng hai model đúng chữ ký RVC 40 kHz:
- `voice_fake_light.onnx`: sóng sin theo `pitchf`, biên độ theo năng lượng `feats` — gần như 0 chi phí, nghe được, kiểm đường ống/pitch.
- `voice_fake_cost.onnx`: chồng Conv/ConvTranspose kiểu HiFi-GAN đúng kênh của RVC v2 40k (512→256→128→64→32, upsample 10·10·2·2,
  3 resblock k=3/7/11): **45,7 GMAC mỗi giây âm thanh** (tính từ graph), 56 MB — cùng cỡ file `simple.onnx` của RVC thật.
  Trọng số ngẫu nhiên → ra nhiễu. **Không phải generator thật; chi phí generator thật là ẩn số lớn nhất còn lại.**

## Đo

```
scripts/fetch_models.sh /path/to/models && scripts/make_fake_voice.py /path/to/models   # (python -I, cần onnx+numpy)
cargo run -p timbre-vc --release --example vc_bench -- /path/to/models samples/linh.wav /tmp/out.wav
# máy đang tải nặng: VC_CPU=1 VC_THREADS=1 (đo thời gian CPU luồng). Các biến khác: xem đầu file example.
```

## Kết quả đo (MacBook M1 Pro, 2026-12-15, `--release`)

Máy lúc đo có load average ~150 (nhiều phiên khác đang build) nên số **treo tường nhiều luồng không dùng được**.
Bảng dưới là **thời gian CPU của một luồng** (`VC_CPU=1 VC_THREADS=1`, ngữ cảnh trái 100 ms, RTF = p95 / khối,
trễ đầu-cuối = khối + xfade 20 + search 10 + p95 tính toán). Cổng: RTF < 0.5 VÀ trễ ≤ 300 ms.

| f0 | generator | khối 100 | khối 160 | khối 240 | khối 400 |
|---|---|---|---|---|---|
| RMVPE | giả-cost | 1.92 / 322 ms | 1.90 / 494 ms | 0.68 / 434 ms | 0.49 / 627 ms |
| RMVPE | giả-light | 1.04 / 234 ms | 0.69 / 300 ms | 0.50 / 389 ms | 0.34 / 567 ms |
| YIN | giả-cost | 1.08 / 238 ms | 0.70 / 302 ms | 0.62 / 418 ms | 0.45 / 610 ms |
| YIN | giả-light | 0.61 / 191 ms | **0.49 / 269 ms** | 0.35 / 354 ms | 0.27 / 538 ms |

Chỉ ô YIN + generator-nhẹ (chỉ đo ContentVec + f0) đạt, và nó KHÔNG gồm chi phí generator. Với generator-cost, một luồng không đạt.
Chưa đo được nhiều luồng sạch. ContentVec là tầng nặng nhất (50–95 ms/khối), RMVPE ~36 ms phẳng, generator-cost 37–75 ms, YIN 2–5 ms.

macOS: `build.rs` link `libclang_rt.osx.a` (bản ORT dựng sẵn cần `___isPlatformVersionAtLeast`).

## Nạp onnxruntime

Crate dùng `ort` với feature `load-dynamic`: onnxruntime được nạp lúc chạy (đặt `ORT_DYLIB_PATH` tới `onnxruntime.dll`/`libonnxruntime.dylib`, hoặc để cạnh exe). Lý do: bản link tĩnh dựng sẵn dùng CRT động (/MD), xung đột với crt-static của Timbre trên Windows (lỗi LNK2001 `__imp_strtol` trên CI).
