import CoreGraphics
import Foundation
let windows = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]] ?? []
var best: (Int, Double) = (0, 0)
for window in windows where (window[kCGWindowOwnerName as String] as? String ?? "").hasPrefix("Ardia") {
  let bounds = window[kCGWindowBounds as String] as? [String: Double] ?? [:]
  let area = (bounds["Width"] ?? 0) * (bounds["Height"] ?? 0)
  if area > best.1 { best = (window[kCGWindowNumber as String] as? Int ?? 0, area) }
}
print(best.0)
