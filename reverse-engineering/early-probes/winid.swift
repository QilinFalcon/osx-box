import CoreGraphics
let all = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as! [[String: Any]]
for w in all { let o = w["kCGWindowOwnerName"] as? String ?? ""; let b = w["kCGWindowBounds"] as! [String: Any]
  let h = b["Height"] as! Double; if h > 300, o.lowercased().contains("win") || o.lowercased().contains("wine") || o.lowercased().contains("game") { print(w["kCGWindowNumber"]!, o, b["Width"]!, h, w["kCGWindowIsOnscreen"] ?? 0) } }
