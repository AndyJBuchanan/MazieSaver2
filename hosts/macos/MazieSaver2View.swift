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
    }

    @objc private func willStop()
    {
        stopAnimation()
        DispatchQueue.main.asyncAfter(deadline: .now() + 2) { exit(0) }
    }

    override func startAnimation()
    {
        super.startAnimation()
        lastFrame = CACurrentMediaTime()
    }

    override func stopAnimation()
    {
        super.stopAnimation()
        release()
    }

    override func animateOneFrame()
    {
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
            log.notice("\(text, privacy: .public)")
        }

        // One line in the system log after about 5 seconds, to diagnose a black screen.
        ticks += 1
        if ticks == 300
        {
            let visible = window?.occlusionState.contains(.visible) ?? false
            log.notice("drew \(self.framesDrawn, privacy: .public) of \(self.ticks, privacy: .public) frames, preview \(self.isPreview, privacy: .public), window visible \(visible, privacy: .public)")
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
        engine = mazie_new(Unmanaged.passUnretained(metalLayer).toOpaque(),
                           UInt32(size.width), UInt32(size.height), cellScale,
                           UInt64.random(in: .min ... .max))
        failed = engine == nil
        log.notice("start \(Int(size.width), privacy: .public)x\(Int(size.height), privacy: .public), failed \(self.failed, privacy: .public)")
    }

    private func release()
    {
        mazie_free(engine)
        engine = nil
    }

    deinit
    {
        DistributedNotificationCenter.default().removeObserver(self)
        mazie_free(engine)
    }
}
