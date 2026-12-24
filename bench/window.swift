// Waits until the program with this id shows a window, then prints the time in ms.
import CoreGraphics
import Foundation
let pid = Int(CommandLine.arguments[1])!
let end = Date().addingTimeInterval(40)
while Date() < end {
  let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
  for w in list where (w[kCGWindowOwnerPID as String] as? Int) == pid && (w[kCGWindowLayer as String] as? Int) == 0 {
    let b = w[kCGWindowBounds as String] as? [String: Double] ?? [:]
    if (b["Width"] ?? 0) > 500 { print(Int(Date().timeIntervalSince1970 * 1000)); exit(0) }
  }
  usleep(4000)
}
exit(1)
