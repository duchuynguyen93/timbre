#!/usr/bin/env bash
# Tải ContentVec + RMVPE ONNX (CHỈ model đặc trưng/f0, không có model giọng) và kiểm SHA-256.
# Dùng:  scripts/fetch_models.sh <thư mục đích>      (đặt NGOÀI repo; ~740 MB)
set -euo pipefail
dir="${1:?thiếu thư mục đích}"
mkdir -p "$dir"
fetch() { # tên url sha256
  local f="$dir/$1"
  if [ -f "$f" ] && [ "$(shasum -a 256 "$f" | cut -d' ' -f1)" = "$3" ]; then echo "ok  $1"; return; fi
  curl -fL -o "$f" "$2"
  [ "$(shasum -a 256 "$f" | cut -d' ' -f1)" = "$3" ] || { echo "SAI HASH $1" >&2; rm -f "$f"; exit 1; }
  echo "tải $1"
}
# RMVPE — repo chính thức của RVC, MIT, 361 688 443 B
fetch rmvpe.onnx https://huggingface.co/lj1995/VoiceConversionWebUI/resolve/main/rmvpe.onnx \
  5370e71ac80af8b4b7c793d27efd51fd8bf962de3a7ede0766dac0befa3660fd
# ContentVec (output unit12, 768 chiều) — wok000/weights_gpl, repo gắn GPL-3.0 (xem README: vấn đề giấy phép), 378 550 151 B
fetch contentvec-f.onnx https://huggingface.co/wok000/weights_gpl/resolve/main/content-vec/contentvec-f.onnx \
  4b31ed3d95a568fab7952de923ff7f7d3d17128ea6fce69f665509d24c3156db
