# Ký số release bằng SignPath (chuẩn bị, chưa bật)

`release.yml` đã có sẵn các bước ký `timbre.exe` (trước khi đóng installer, nên bản trong installer
và portable zip đều là bản đã ký) và `Timbre-<ver>-setup.exe`. Các bước này chỉ chạy khi secret
`SIGNPATH_API_TOKEN` có giá trị; không có thì build y như cũ.

## Việc cần làm một lần
1. Đăng ký SignPath Foundation (miễn phí cho dự án mã nguồn mở): https://signpath.org/ , nộp
   repo public `duchuynguyen93/timbre`. Chờ được duyệt (chứng chỉ do SignPath Foundation cấp).
2. Trên SignPath tạo project (slug ví dụ `timbre`), gắn trusted build system **GitHub.com**
   và liên kết repo.
3. Tạo 2 artifact configuration (zip root chứa đúng 1 file, ký bằng Authenticode):
   - `exe`: file `timbre.exe`
   - `setup`: file `Timbre-*-setup.exe`
   (Action tải về dạng zip rồi giải nén; workflow lấy file theo tên.)
4. Tạo signing policy (ví dụ `release-signing`), bật yêu cầu nguồn gốc từ GitHub Actions.
5. Tạo API token cho CI user có quyền submit.

## Cấu hình GitHub (Settings -> Secrets and variables -> Actions)
Secret:
- `SIGNPATH_API_TOKEN`

Variables:
- `SIGNPATH_ORGANIZATION_ID`
- `SIGNPATH_PROJECT_SLUG`
- `SIGNPATH_SIGNING_POLICY_SLUG`
- `SIGNPATH_EXE_ARTIFACT_CONFIGURATION_SLUG`
- `SIGNPATH_SETUP_ARTIFACT_CONFIGURATION_SLUG`

## Ghi chú
- Action dùng: `signpath/github-action-submit-signing-request@v3.2` (kiểm lại bản mới khi bật).
- Policy có thể bắt duyệt tay: job sẽ chờ tối đa 600 s (mặc định của action).
- Chưa ký `timbre-cli.exe`; thêm một cặp bước nữa nếu cần.
- Chưa thử chạy thật: lần đầu bật nên chạy `workflow_dispatch` và xem bước
  `Get-AuthenticodeSignature` in `Status: Valid`.
