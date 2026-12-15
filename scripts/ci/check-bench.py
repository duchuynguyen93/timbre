#!/usr/bin/env python3
"""Đọc output của `bench_chain`, so với scripts/ci/perf-budget.json.

Dòng cần parse: `Low/Light: 60 s trong 1.23 s -> hệ số realtime 0.020 (peak 0.50)`
Dùng: check-bench.py <bench-output.txt> [<exe-path>]
Ghi bảng vào $GITHUB_STEP_SUMMARY nếu có. Thoát 1 nếu vượt ngân sách.
"""
import json
import os
import re
import sys
from pathlib import Path

LINE = re.compile(r"^(\w+)/(\w+):.*hệ số realtime ([0-9.]+)")


def main() -> int:
    budget = json.loads((Path(__file__).parent / "perf-budget.json").read_text(encoding="utf-8"))
    rows = []
    for raw in Path(sys.argv[1]).read_text(encoding="utf-8").splitlines():
        m = LINE.match(raw.strip())
        if m:
            rows.append((m.group(1), m.group(2), float(m.group(3))))
    if not rows:
        print("Không parse được dòng nào từ output bench_chain", file=sys.stderr)
        return 1

    failed = False
    out = ["### DSP bench_chain", "", "| Cấu hình | Realtime | Ngân sách | Kết quả |", "|---|---|---|---|"]
    for mode, engine, rt in rows:
        limit = budget["realtime"].get(engine)
        if limit is None:
            out.append(f"| {mode}/{engine} | {rt:.3f} | - | - |")
            continue
        ok = rt <= limit
        failed |= not ok
        out.append(f"| {mode}/{engine} | {rt:.3f} | {limit} | {'OK' if ok else 'VƯỢT'} |")

    if len(sys.argv) > 2:
        size = Path(sys.argv[2]).stat().st_size / (1024 * 1024)
        limit = budget["exe_size_mb"]
        ok = size <= limit
        failed |= not ok
        out += ["", "### Kích thước exe", "", "| File | MB | Ngân sách MB | Kết quả |", "|---|---|---|---|",
                f"| {Path(sys.argv[2]).name} | {size:.2f} | {limit} | {'OK' if ok else 'VƯỢT'} |",
                "", "_Ngân sách khởi điểm, chỉnh trong scripts/ci/perf-budget.json sau lần chạy đầu._"]

    text = "\n".join(out)
    print(text)
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as f:
            f.write(text + "\n")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
