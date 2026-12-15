// In ra CGWindowID của cửa sổ lớn nhất thuộc một pid (dùng cho `screencapture -l`).
// Chạy: swift scripts/window_id.swift <pid>
import CoreGraphics
import Foundation

guard CommandLine.arguments.count > 1, let pid = Int32(CommandLine.arguments[1]) else {
    FileHandle.standardError.write(Data("usage: window_id.swift <pid>\n".utf8))
    exit(2)
}
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
var best: (id: Int, area: Double)?
for w in list where (w[kCGWindowOwnerPID as String] as? Int32) == pid {
    guard let id = w[kCGWindowNumber as String] as? Int,
        let b = w[kCGWindowBounds as String] as? [String: Double]
    else { continue }
    let area = (b["Width"] ?? 0) * (b["Height"] ?? 0)
    if best == nil || area > best!.area { best = (id, area) }
}
if let best { print(best.id) } else { exit(1) }
