// VDMCP Target — macOS AppKit probe for the VirtualDesktopMCP smoke tests.
// Mirrors the Win32 probe: Button "Increment", CheckBox "Enable me",
// Static "Count: N", Edit with accessibility identifier "101"; logs
// start/window_created/controls_created/button/checkbox/edit/click/key/text/destroy
// to the file given by --log; mirrors typed text into the window title.
// Click coordinates are logged frame-relative with a top-left origin
// (the VDMCP macOS "client" coordinate system).

import Cocoa

var logPath = NSTemporaryDirectory() + "vdmcp-target.log"
var typedText = ""
var counter = 0

func logLine(_ s: String) {
    let line = s + "\n"
    guard let data = line.data(using: .utf8) else { return }
    if let h = FileHandle(forWritingAtPath: logPath) {
        h.seekToEndOfFile()
        h.write(data)
        h.closeFile()
    } else {
        _ = FileManager.default.createFile(atPath: logPath, contents: data)
    }
}

final class TargetView: NSView {
    override var acceptsFirstResponder: Bool { return true }

    // Deliver the click even when the window is not key yet (background input).
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { return true }

    override func draw(_ dirtyRect: NSRect) {
        NSColor(calibratedRed: 0.176, green: 0.416, blue: 0.310, alpha: 1.0).setFill()
        bounds.fill()
        let text = "VDMCP Target | " + typedText
        let attrs: [NSAttributedString.Key: Any] = [
            .foregroundColor: NSColor.white,
            .font: NSFont.systemFont(ofSize: 16.0),
        ]
        let size = (text as NSString).size(withAttributes: attrs)
        let rect = NSRect(
            x: (bounds.width - size.width) / 2.0,
            y: (bounds.height - size.height) / 2.0,
            width: size.width,
            height: size.height
        )
        (text as NSString).draw(in: rect, withAttributes: attrs)
    }

    override func mouseDown(with event: NSEvent) {
        logClick(event, right: false)
    }

    override func rightMouseDown(with event: NSEvent) {
        logClick(event, right: true)
    }

    func logClick(_ event: NSEvent, right: Bool) {
        guard let w = self.window else { return }
        let p = event.locationInWindow
        let x = Int(p.x.rounded())
        let y = Int((w.frame.height - p.y).rounded())
        logLine("click \(x) \(y) \(right ? "right" : "left")")
    }

    override func keyDown(with event: NSEvent) {
        // Log the virtual key code like the Win32 probe's "key <vk>" line
        // (macOS: return = 36, tab = 48, escape = 53, space = 49 ...).
        logLine("key \(event.keyCode)")
        if let chars = event.characters {
            typedText += chars
            logLine("text \(typedText)")
            window?.title = "VDMCP Target | \(typedText)"
            needsDisplay = true
        }
    }
}

final class AppController: NSObject, NSApplicationDelegate, NSTextFieldDelegate {
    var window: NSWindow!
    var view: TargetView!
    var countLabel: NSTextField!
    var checkBox: NSButton!
    var editField: NSTextField!
    var lastLoggedEdit = ""

    func frameFor(_ x: CGFloat, _ yTop: CGFloat, _ w: CGFloat, _ h: CGFloat, _ contentHeight: CGFloat) -> NSRect {
        return NSRect(x: x, y: contentHeight - yTop - h, width: w, height: h)
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let contentHeight: CGFloat = 320.0
        let rect = NSRect(x: 100.0, y: 100.0, width: 480.0, height: contentHeight)
        window = NSWindow(
            contentRect: rect,
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered,
            defer: false
        )
        window.title = "VDMCP Target"
        view = TargetView(frame: NSRect(x: 0.0, y: 0.0, width: 480.0, height: contentHeight))
        window.contentView = view

        let button = NSButton(title: "Increment", target: self, action: #selector(increment(_:)))
        button.frame = frameFor(20.0, 20.0, 140.0, 32.0, contentHeight)
        view.addSubview(button)

        let cb = NSButton(checkboxWithTitle: "Enable me", target: self, action: #selector(toggleCheck(_:)))
        cb.frame = frameFor(20.0, 62.0, 140.0, 24.0, contentHeight)
        view.addSubview(cb)
        checkBox = cb

        let label = NSTextField(labelWithString: "Count: 0")
        label.frame = frameFor(180.0, 24.0, 140.0, 24.0, contentHeight)
        view.addSubview(label)
        countLabel = label

        let edit = NSTextField(string: "")
        edit.frame = frameFor(20.0, 100.0, 260.0, 26.0, contentHeight)
        edit.delegate = self
        edit.setAccessibilityIdentifier("101")
        view.addSubview(edit)
        editField = edit

        // AXValue writes from another process change stringValue without a
        // controlTextDidChange notification, so poll the field as well.
        let timer = Timer(timeInterval: 0.1, repeats: true) { [weak self] _ in
            self?.logEditIfChanged()
        }
        RunLoop.main.add(timer, forMode: .common)

        window.makeKeyAndOrderFront(nil)
        window.makeFirstResponder(view)
        NSApp.activate(ignoringOtherApps: true)
        logLine("window_created")
        logLine("controls_created")
    }

    @objc func increment(_ sender: Any?) {
        counter += 1
        logLine("button \(counter)")
        countLabel.stringValue = "Count: \(counter)"
    }

    @objc func toggleCheck(_ sender: NSButton) {
        logLine("checkbox \(sender.state == .on ? 1 : 0)")
    }

    func logEditIfChanged() {
        guard let field = editField else { return }
        let value = field.stringValue
        if value != lastLoggedEdit {
            lastLoggedEdit = value
            logLine("edit \(value)")
        }
    }

    func controlTextDidChange(_ obj: Notification) {
        logEditIfChanged()
    }

    func applicationWillTerminate(_ notification: Notification) {
        logLine("destroy")
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        return true
    }
}

var argIndex = 1
let arguments = CommandLine.arguments
while argIndex < arguments.count {
    if arguments[argIndex] == "--log" && argIndex + 1 < arguments.count {
        logPath = arguments[argIndex + 1]
        argIndex += 2
    } else {
        argIndex += 1
    }
}
logLine("start")

let app = NSApplication.shared
app.setActivationPolicy(.regular)
let controller = AppController()
app.delegate = controller
app.run()
