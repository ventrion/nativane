// The screen of macOS for `nativane-gallery`, and a user in front of it:
//   screen <verb> [arguments...]
// Places are in pixels of the main screen. It changes settings of the session
// and needs the permissions of a runner.
import AppKit

let arguments = Array(CommandLine.arguments.dropFirst())
let scale = NSScreen.screens.first?.backingScaleFactor ?? 1

func run(_ program: String, _ values: [String]) {
    let process = Process()
    process.executableURL = URL(fileURLWithPath: program)
    process.arguments = values
    try? process.run()
    process.waitUntilExit()
    if process.terminationStatus != 0 { exit(process.terminationStatus) }
}

func script(_ text: String) {
    run("/usr/bin/osascript", ["-e", text])
}

func windows(of pid: Int32) -> [CGRect] {
    let options: CGWindowListOption = [.optionOnScreenOnly, .excludeDesktopElements]
    let list = CGWindowListCopyWindowInfo(options, kCGNullWindowID) as? [[String: Any]] ?? []
    return list.compactMap { window in
        guard window[kCGWindowOwnerPID as String] as? Int32 == pid,
            let bounds = window[kCGWindowBounds as String] as? NSDictionary,
            let rect = CGRect(dictionaryRepresentation: bounds),
            rect.width > 1, rect.height > 1,
            // The menu bar of the application is not one of its windows.
            !(rect.origin.y == 0 && rect.height < 50)
        else { return nil }
        return rect
    }
}

func printed(_ rect: CGRect) {
    let pixels = [rect.origin.x, rect.origin.y, rect.width, rect.height]
    print(pixels.map { String(Int(($0 * scale).rounded())) }.joined(separator: " "))
}

func point(_ x: String, _ y: String) -> CGPoint {
    CGPoint(x: Double(x)! / scale, y: Double(y)! / scale)
}

func mouse(_ type: CGEventType, at place: CGPoint, button: CGMouseButton) {
    CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: place, mouseButton: button)?
        .post(tap: .cghidEventTap)
    usleep(100_000)
}

func front(_ pid: Int32) {
    NSRunningApplication(processIdentifier: pid)?.activate(options: [.activateAllWindows])
    usleep(300_000)
}

switch arguments.first {
case "scheme":
    let dark = arguments[1] == "dark"
    script("tell application \"System Events\" to tell appearance preferences to set dark mode to \(dark)")
    usleep(1_000_000)
case "windows":
    for rect in windows(of: Int32(arguments[1])!) { printed(rect) }
case "screen":
    run("/usr/sbin/screencapture", ["-x", "-m", "-t", "png", arguments[1]])
case "menubar":
    let screen = NSScreen.screens[0]
    let height = screen.frame.maxY - screen.visibleFrame.maxY
    printed(CGRect(x: 0, y: 0, width: screen.frame.width, height: height))
case "arrange":
    front(Int32(arguments[1])!)
    let size = NSScreen.screens[0].frame.size
    mouse(.mouseMoved, at: CGPoint(x: size.width - 2, y: size.height - 2), button: .left)
case "key":
    let pid = Int32(arguments[1])!
    front(pid)
    if arguments[2] == "menu" {
        // The first menu after that of Apple and that of the application.
        script(
            "tell application \"System Events\" to tell (first process whose unix id is \(pid)) "
                + "to click menu bar item 3 of menu bar 1")
    } else {
        for down in [true, false] {
            CGEvent(keyboardEventSource: nil, virtualKey: 49, keyDown: down)?.post(tap: .cghidEventTap)
        }
    }
case "context":
    let place = point(arguments[1], arguments[2])
    mouse(.mouseMoved, at: place, button: .left)
    mouse(.rightMouseDown, at: place, button: .right)
    mouse(.rightMouseUp, at: place, button: .right)
default:
    fputs("no such verb\n", stderr)
    exit(2)
}
