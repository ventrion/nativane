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

struct Window {
    let id: Int
    let rect: CGRect
}

// Front to back. The panels for files are drawn by a service of macOS, which has
// windows while an application shows one.
func windows(of pid: Int32) -> [Window] {
    let options: CGWindowListOption = [.optionOnScreenOnly, .excludeDesktopElements]
    let list = CGWindowListCopyWindowInfo(options, kCGNullWindowID) as? [[String: Any]] ?? []
    return list.compactMap { window in
        let owner = window[kCGWindowOwnerName as String] as? String ?? ""
        guard window[kCGWindowOwnerPID as String] as? Int32 == pid || owner.contains("Open and Save"),
            let id = window[kCGWindowNumber as String] as? Int,
            let bounds = window[kCGWindowBounds as String] as? NSDictionary,
            let rect = CGRect(dictionaryRepresentation: bounds),
            rect.width > 1, rect.height > 1,
            // The menu bar of the application is not one of its windows.
            !(rect.origin.y == 0 && rect.height < 50)
        else { return nil }
        return Window(id: id, rect: rect)
    }
}

func pixels(_ rect: CGRect) -> String {
    let values = [rect.origin.x, rect.origin.y, rect.width, rect.height]
    return values.map { String(Int(($0 * scale).rounded())) }.joined(separator: " ")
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
case "icon":
    // A Mac whose IconServices do not answer holds up every program that asks
    // for its icon, as the dialogs of AppKit do.
    let done = DispatchSemaphore(value: 0)
    Thread.detachNewThread {
        _ = NSImage(named: NSImage.applicationIconName)?.tiffRepresentation
        done.signal()
    }
    let answered = done.wait(timeout: .now() + 60) == .success
    print(answered ? "answered" : "silent")
    exit(0)
case "scheme":
    let dark = arguments[1] == "dark"
    script("tell application \"System Events\" to tell appearance preferences to set dark mode to \(dark)")
    usleep(1_000_000)
case "windows":
    for window in windows(of: Int32(arguments[1])!) { print(pixels(window.rect)) }
case "layers":
    // A picture of each window alone, back to front: its corners are
    // transparent there, and on the screen they are not.
    for (index, window) in windows(of: Int32(arguments[1])!).reversed().enumerated() {
        let file = "\(arguments[2])/layer-\(index).png"
        run("/usr/sbin/screencapture", ["-x", "-o", "-a", "-t", "png", "-l", String(window.id), file])
        print("\(pixels(window.rect)) \(file)")
    }
case "screen":
    run("/usr/sbin/screencapture", ["-x", "-m", "-t", "png", arguments[1]])
case "scale":
    print(Double(scale))
case "menubar":
    let screen = NSScreen.screens[0]
    let height = screen.frame.maxY - screen.visibleFrame.maxY
    print(pixels(CGRect(x: 0, y: 0, width: screen.frame.width, height: height)))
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
    }
case "press":
    let place = point(arguments[1], arguments[2])
    mouse(.mouseMoved, at: place, button: .left)
    mouse(.leftMouseDown, at: place, button: .left)
    mouse(.leftMouseUp, at: place, button: .left)
case "context":
    let place = point(arguments[1], arguments[2])
    mouse(.mouseMoved, at: place, button: .left)
    mouse(.rightMouseDown, at: place, button: .right)
    mouse(.rightMouseUp, at: place, button: .right)
default:
    fputs("no such verb\n", stderr)
    exit(2)
}
