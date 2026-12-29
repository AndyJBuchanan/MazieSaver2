// Checks that a saver started again just after it was dismissed is not killed by the
// exit still waiting from the first run, and that a dismissed one does exit.
//
// swiftc hosts/macos/restarttest.swift -o build/legacyScreenSaver-restarttest
// build/legacyScreenSaver-restarttest build/MazieSaver2.saver
//
// The name matters: the saver only ever exits inside a process named like Apple's host.
// Each case runs in a process of its own, as passing or failing may end it.

import ScreenSaver

let cases = ["same", "new", "dismissed"]

func run(_ name: String, _ path: String)
{
    let app = NSApplication.shared
    app.setActivationPolicy(.accessory)
    app.finishLaunching()
    let bundle = Bundle(path: path)!
    _ = bundle.load()
    let type = bundle.principalClass as! ScreenSaverView.Type
    let frame = NSRect(x: 0, y: 0, width: 480, height: 300)
    var kept: [NSWindow] = []
    var views: [ScreenSaverView] = []
    func show() -> ScreenSaverView
    {
        let window = NSWindow(contentRect: frame, styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        let view = type.init(frame: frame, isPreview: false)!
        window.contentView = view
        window.orderFrontRegardless()
        kept.append(window)
        views.append(view)
        return view
    }
    func spin(_ seconds: Double)
    {
        // Frames come from the view's own timer. Drawing them from here as well keeps
        // the main queue too busy for the waiting exit.
        RunLoop.main.run(until: Date(timeIntervalSinceNow: seconds))
    }
    // Called directly: the real notification would reach every saver on the Mac.
    func dismiss() { views.forEach { $0.perform(NSSelectorFromString("willStop")) } }

    let first = show()
    first.startAnimation()
    spin(1)
    dismiss()
    spin(1.5)
    if name == "same" { first.startAnimation() }
    if name == "new" { show().startAnimation() }
    spin(3)
    // Still here. Dismissed again, it must exit with 0 before this ends.
    if name == "dismissed" { exit(3) }
    dismiss()
    print("alive")
    fflush(stdout)
    spin(4)
    exit(3)
}

let path = CommandLine.arguments[1]
if CommandLine.arguments.count > 2 { run(CommandLine.arguments[2], path) }

let children = cases.map
{ name -> (String, Process, Pipe) in
    let child = Process(), pipe = Pipe()
    child.executableURL = Bundle.main.executableURL
    child.arguments = [path, name]
    child.standardOutput = pipe
    try! child.run()
    return (name, child, pipe)
}
var failed = false
for (name, child, pipe) in children
{
    let alive = String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self).contains("alive")
    child.waitUntilExit()
    let good = child.terminationStatus == 0 && child.terminationReason == .exit && alive == (name != "dismissed")
    print("\(good ? "ok  " : "FAIL") \(name): kept running \(alive), exit \(child.terminationStatus)")
    if !good { failed = true }
}
print(failed ? "FAILED" : "all passed")
exit(failed ? 1 : 0)
