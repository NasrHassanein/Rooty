// Dump the macOS accessibility (AX) tree of the process with pid argv[1] (spike T009).
import ApplicationServices
import Foundation

func attr(_ el: AXUIElement, _ name: String) -> AnyObject? {
    var v: AnyObject?
    return AXUIElementCopyAttributeValue(el, name as CFString, &v) == .success ? v : nil
}

func walk(_ el: AXUIElement, _ depth: Int) {
    let role = attr(el, kAXRoleAttribute) as? String ?? "?"
    let sub = attr(el, kAXSubroleAttribute) as? String ?? ""
    let title = attr(el, kAXTitleAttribute) as? String ?? ""
    let desc = attr(el, kAXDescriptionAttribute) as? String ?? ""
    let value = attr(el, kAXValueAttribute).map { "\($0)" } ?? ""
    var extra = ""
    if let headers = attr(el, kAXColumnHeaderUIElementsAttribute) as? [AXUIElement] {
        extra += " headers=" + headers.map { (attr($0, kAXTitleAttribute) as? String) ?? (attr($0, kAXDescriptionAttribute) as? String) ?? "?" }.joined(separator: ",")
    }
    if let rows = attr(el, kAXRowsAttribute) as? [AXUIElement] { extra += " rows=\(rows.count)" }
    if let live = attr(el, "AXARIALive") as? String { extra += " live=\(live)" }
    print("SPIKE ax \(String(repeating: "  ", count: depth))\(role)/\(sub) title='\(title)' desc='\(desc)' value='\(value.prefix(60))'\(extra)")
    if let kids = attr(el, kAXChildrenAttribute) as? [AXUIElement] {
        for k in kids { walk(k, depth + 1) }
    }
}

print("SPIKE ax trusted=\(AXIsProcessTrusted())")
let app = AXUIElementCreateApplication(pid_t(CommandLine.arguments[1])!)
// Ask the app to build its tree (as VoiceOver would).
AXUIElementSetAttributeValue(app, "AXEnhancedUserInterface" as CFString, kCFBooleanTrue)
AXUIElementSetAttributeValue(app, "AXManualAccessibility" as CFString, kCFBooleanTrue)
// The first request activates GPUI's AccessKit adapter; the tree arrives next frame.
var kids: AnyObject?
AXUIElementCopyAttributeValue(app, kAXChildrenAttribute as CFString, &kids)
if let wins = attr(app, kAXWindowsAttribute) as? [AXUIElement] { for w in wins { _ = attr(w, kAXChildrenAttribute) } }
Thread.sleep(forTimeInterval: 2.0)
walk(app, 0)
// Notice text a second later (live region announcement target).
Thread.sleep(forTimeInterval: 1.0)
print("SPIKE ax second_pass")
walk(app, 0)
