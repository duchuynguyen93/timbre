# Third-party code

`vendor/` chứa mã nguồn bên thứ ba, chép nguyên văn (không sửa):

- **Signalsmith Stretch** 1.3.1 — `vendor/signalsmith-stretch/` (MIT, Geraint Luff / Signalsmith Audio). https://github.com/Signalsmith-Audio/signalsmith-stretch
- **Signalsmith Linear** — `vendor/signalsmith-linear/` (MIT, Signalsmith Audio). https://github.com/Signalsmith-Audio/linear
- `vendor/LICENSE-wrapper.md` — license (MIT) của crate `signalsmith-stretch` 0.1.3 (Colin Marc) mà bản chép này lấy ra.

Nguồn chép: crate `signalsmith-stretch` 0.1.3 trên crates.io. Chỉ giữ header cần thiết
(bỏ web/, cmd/, tests/); wrapper C++ trong `cpp/` là viết mới (mono, không cấp phát khi process).
Không dùng bindgen: khai báo FFI viết tay trong `src/lib.rs`.
