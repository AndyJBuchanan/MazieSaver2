// Thin shell: owns the view and the Metal layer. All drawing is in Rust.

import ScreenSaver
import QuartzCore
import os

// Public, so that the messages are readable in the system log.
private let log = Logger(subsystem: "uk.co.globbits.MazieSaver2", category: "saver")

// wgpu skips drawing if the window of the layer's delegate is hidden. Apple's
// screensaver host reports our window as hidden even while it is on screen, so
// the Metal layer gets a delegate which has no window to report.
private final class LayerDelegate: NSObject, CALayerDelegate
{
    @objc var window: NSWindow? { nil }

    func action(for layer: CALayer, forKey event: String) -> CAAction? { NSNull() }
}

@objc(MazieSaver2View)
final class MazieSaver2View: ScreenSaverView
{
    private var engine: OpaquePointer?
    private let metalLayer = CAMetalLayer()
    private let layerDelegate = LayerDelegate()
    private var lastFrame = CACurrentMediaTime()
    @objc private(set) var framesDrawn = 0
    private var failed = false
    private var ticks = 0
    private var settingsUsed = ""

    // Several instances can share one host process (one per screen, plus the
    // preview), and their log lines are mixed. Each is numbered from 1 in its process.
    private static var instanceCount = 0
    private let id: Int = { instanceCount += 1; return instanceCount }()

    // Where this instance is, for the log.
    private var place: String
    {
        let screen = window?.screen.map { "\(Int($0.frame.width))x\(Int($0.frame.height))" } ?? "no screen"
        let onScreen = window?.occlusionState.contains(.visible) ?? false
        return "screen \(screen), window \(window != nil), visible \(onScreen), preview \(isPreview), animating \(isAnimating), settings running \(Self.settingsRunning)"
    }

    private func note(_ what: String)
    {
        let pid = ProcessInfo.processInfo.processIdentifier
        log.notice("#\(self.id, privacy: .public) pid \(pid, privacy: .public) \(what, privacy: .public)")
    }

    override init?(frame: NSRect, isPreview: Bool)
    {
        super.init(frame: frame, isPreview: isPreview)
        setUp()
    }

    required init?(coder: NSCoder)
    {
        super.init(coder: coder)
        setUp()
    }

    private func setUp()
    {
        let info = Bundle(for: Self.self).infoDictionary
        let version = info?["CFBundleShortVersionString"] as? String ?? "unknown"
        let build = info?["CFBundleVersion"] as? String ?? "unknown"
        note("init, version \(version) (build \(build)), \(place)")
        keepRunning()
        animationTimeInterval = 1.0 / 60.0
        // The Metal layer is a child of the view's own layer, not the view's layer.
        layer = CALayer()
        wantsLayer = true
        metalLayer.delegate = layerDelegate
        layer?.addSublayer(metalLayer)

        // Recent macOS versions can leave the screensaver host running after the
        // saver is dismissed. Only ever exit inside Apple's host process.
        if !isPreview && ProcessInfo.processInfo.processName.contains("legacyScreenSaver")
        {
            DistributedNotificationCenter.default().addObserver(
                self, selector: #selector(willStop),
                name: Notification.Name("com.apple.screensaver.willstop"), object: nil)
        }
        watchSettings()
    }

    // System Settings creates instances for its own previews and, when it quits,
    // never stops them: they go on drawing, unseen (found on macOS 26, 1 December
    // 2026). An instance made while Settings was running is orphaned when Settings
    // quits: it stops drawing and frees its engine. If the host later starts it
    // again (startAnimation), it resumes. Its process is left running.
    private static let settingsID = "com.apple.systempreferences"
    private static var settingsRunning: Bool
    {
        !NSRunningApplication.runningApplications(withBundleIdentifier: settingsID).isEmpty
    }
    private var bornWithSettings = false
    private var pollSaw = false
    private var poll: Timer?
    private var orphaned = false
    private var hadWindow = false

    private func orphanIfSettingsGone(_ why: String)
    {
        if bornWithSettings && !isPreview && !orphaned && !Self.settingsRunning { orphan(why) }
    }

    private func orphan(_ why: String)
    {
        orphaned = true
        note("orphaned: \(why), \(place)")
        stopAnimation()
    }

    private func watchSettings()
    {
        pollSaw = Self.settingsRunning
        bornWithSettings = pollSaw
        note("settings running \(pollSaw) at birth")
        NSWorkspace.shared.notificationCenter.addObserver(
            self, selector: #selector(workspaceEvent(_:)),
            name: NSWorkspace.didTerminateApplicationNotification, object: nil)
        NSWorkspace.shared.notificationCenter.addObserver(
            self, selector: #selector(workspaceEvent(_:)),
            name: NSWorkspace.didLaunchApplicationNotification, object: nil)
        poll = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            guard let self else { return }
            let now = Self.settingsRunning
            if now != self.pollSaw
            {
                self.pollSaw = now
                self.note("poll: settings running \(now), born with settings \(self.bornWithSettings), \(self.place)")
            }
            self.orphanIfSettingsGone("poll saw settings gone")
        }
        RunLoop.main.add(poll!, forMode: .common)
    }

    @objc private func workspaceEvent(_ n: Notification)
    {
        let app = n.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication
        guard app?.bundleIdentifier == Self.settingsID else { return }
        let what = n.name == NSWorkspace.didTerminateApplicationNotification ? "terminated" : "launched"
        note("workspace: settings \(what), born with settings \(bornWithSettings), \(place)")
        if what == "terminated" { orphanIfSettingsGone("settings terminated") }
    }

    // The exit waiting to happen, if any. macOS can start the screensaver again in this
    // same process before it does, and exiting then would leave the screen black.
    private static var exiting: DispatchWorkItem?

    private func keepRunning()
    {
        guard let waiting = Self.exiting else { return }
        waiting.cancel()
        Self.exiting = nil
        note("wanted again, not exiting")
    }

    @objc private func willStop()
    {
        note("willstop, exiting in 2 s, \(place)")
        stopAnimation()
        Self.exiting?.cancel()
        let waiting = DispatchWorkItem { exit(0) }
        Self.exiting = waiting
        DispatchQueue.main.asyncAfter(deadline: .now() + 2, execute: waiting)
    }

    override func startAnimation()
    {
        super.startAnimation()
        keepRunning()
        lastFrame = CACurrentMediaTime()
        // macOS starts the copies it already has again after Options and as the
        // screensaver begins. The engine is made afresh at the next frame.
        if engine != nil && Settings.stored != settingsUsed
        {
            note("settings have changed, starting again")
            release()
        }
        if orphaned { orphaned = false; note("resumed after being orphaned") }
        // Started while Settings is not running: no longer one of its previews.
        if !Self.settingsRunning { bornWithSettings = false }
        note("startAnimation, \(place)")
    }

    override func stopAnimation()
    {
        note("stopAnimation, \(place)")
        super.stopAnimation()
        if isPreview { settingsSheet.closeAlone() }
        release()
    }

    override func animateOneFrame()
    {
        if orphaned { return }
        // An instance whose window has gone has nowhere to draw: free the engine, and
        // draw again if a window comes back.
        if window != nil { hadWindow = true }
        else if hadWindow
        {
            if engine != nil { note("window gone, freeing engine, \(place)") }
            release()
            return
        }
        let size = pixelSize()
        if size != metalLayer.drawableSize { release() }    // first frame, or resized
        if engine == nil && !failed { create(size) }
        let now = CACurrentMediaTime()
        if mazie_frame(engine, now - lastFrame) { framesDrawn += 1 }
        lastFrame = now
        // How well it is keeping up, for testing on other machines.
        while let line = mazie_report(engine)
        {
            let text = String(cString: line)
            log.notice("#\(self.id, privacy: .public) \(text, privacy: .public)")
        }

        // One line after about 5 seconds, to diagnose a black screen, then one every
        // 30 seconds, to show an instance still drawing when nobody can be watching.
        ticks += 1
        if ticks == 300 || ticks % 1800 == 0
        {
            note("drew \(framesDrawn) of \(ticks) frames, \(place)")
        }
    }

    private func pixelSize() -> CGSize
    {
        let scale = window?.backingScaleFactor ?? 2
        return CGSize(width: (bounds.width * scale).rounded(), height: (bounds.height * scale).rounded())
    }

    private func create(_ size: CGSize)
    {
        if size.width < 1 || size.height < 1 { return }

        let scale = window?.backingScaleFactor ?? 2
        metalLayer.frame = bounds
        metalLayer.contentsScale = scale
        metalLayer.drawableSize = size
        // Smaller cells in the little preview.
        let cellScale = Float(isPreview ? scale * 2 / 3 : scale)
        settingsUsed = Settings.stored
        // macOS can run several copies for one screen, and does not say which is seen.
        let screen = window?.screen?.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber
        engine = mazie_new(Unmanaged.passUnretained(metalLayer).toOpaque(),
                           UInt32(size.width), UInt32(size.height), cellScale,
                           UInt64.random(in: .min ... .max), settingsUsed, screen?.uint32Value ?? 0, UInt32(id))
        failed = engine == nil
        log.notice("#\(self.id, privacy: .public) start \(Int(size.width), privacy: .public)x\(Int(size.height), privacy: .public), failed \(self.failed, privacy: .public)")
    }

    // The Options button in System Settings.
    override var hasConfigureSheet: Bool { true }

    private lazy var settingsSheet = SettingsSheet { [weak self] in
        guard let self else { return }
        self.note("settings saved: \(Settings.stored)")
        // The preview starts again with them at its next frame. Other copies read them
        // when they start.
        self.release()
        self.failed = false
    }

    override var configureSheet: NSWindow?
    {
        note("options asked for, \(place)")
        settingsSheet.load()
        // Choosing the saver again, or reopening the Screen Saver window, leaves
        // macOS with a preview that is not on screen, and a sheet on it would not be
        // either (macOS 26). So the settings then have a window of their own.
        if let window, !window.occlusionState.contains(.visible)
        {
            note("preview not on screen, so options get their own window")
            return settingsSheet.openAlone()
        }
        return settingsSheet.window
    }

    private func release()
    {
        if engine != nil { note("release engine") }
        mazie_free(engine)
        engine = nil
    }

    deinit
    {
        note("deinit")
        poll?.invalidate()
        NSWorkspace.shared.notificationCenter.removeObserver(self)
        DistributedNotificationCenter.default().removeObserver(self)
        mazie_free(engine)
    }
}
