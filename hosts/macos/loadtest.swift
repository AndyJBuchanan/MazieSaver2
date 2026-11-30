// Loads the built .saver the way a host would, runs it, stops it, and repeats.
// This is NOT Apple's screensaver host. With --hidden the window is never shown,
// to mimic a host that reports the saver's window as not visible.
import ScreenSaver

let app = NSApplication.shared
app.setActivationPolicy(.regular)
app.finishLaunching()
guard let bundle = Bundle(path: CommandLine.arguments[1]), bundle.load(),
      let type = bundle.principalClass as? ScreenSaverView.Type else { print("load failed"); exit(1) }

// Window visibility is only tracked if application events are processed.
let hidden = CommandLine.arguments.contains("--hidden")

func spin(_ seconds: Double)
{
    let end = Date(timeIntervalSinceNow: seconds)
    while Date() < end
    {
        if let event = app.nextEvent(matching: .any, until: min(end, Date(timeIntervalSinceNow: 0.005)), inMode: .default, dequeue: true)
        {
            app.sendEvent(event)
        }
    }
}

for round in 1...5
{
    weak var released: ScreenSaverView?
    autoreleasepool {
        let frame = NSRect(x: 100, y: 100, width: 640, height: 400)
        let window = NSWindow(contentRect: frame, styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        let view = type.init(frame: NSRect(origin: .zero, size: frame.size), isPreview: false)!
        released = view
        window.contentView = view
        if !hidden
        {
            window.orderFrontRegardless()
            app.activate(ignoringOtherApps: true)
        }
        view.startAnimation()
        let timer = Timer.scheduledTimer(withTimeInterval: view.animationTimeInterval, repeats: true) { _ in view.animateOneFrame() }
        spin(2)
        timer.invalidate()
        view.stopAnimation()
        print("round \(round): \(view.value(forKey: "framesDrawn") as! Int) frames in 2s, window visible: \(window.occlusionState.contains(.visible))")
        window.contentView = nil
        window.close()
    }
    spin(0.5)
    print("round \(round): view released: \(released == nil)")
}
