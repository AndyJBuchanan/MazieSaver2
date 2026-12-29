// Opens the settings sheet of the built .saver, uses its controls, and checks what is
// saved. This is NOT Apple's screensaver host, and keeps its settings apart from the
// real ones, which are in that host's own folder. Removes what it saves.
//     settingstest build/MazieSaver2.saver [picture]
// With a picture name, also draws the sheet to picture-light.png and so on.
import ScreenSaver

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
app.finishLaunching()
guard let bundle = Bundle(path: CommandLine.arguments[1]), bundle.load(),
      let type = bundle.principalClass as? ScreenSaverView.Type,
      let view = type.init(frame: NSRect(x: 0, y: 0, width: 300, height: 190), isPreview: true)
else { print("load failed"); exit(1) }

func stored() -> String? { ScreenSaverDefaults(forModuleWithName: bundle.bundleIdentifier!)!.string(forKey: "settings") }
func clear()
{
    let d = ScreenSaverDefaults(forModuleWithName: bundle.bundleIdentifier!)!
    d.removeObject(forKey: "settings")
    d.synchronize()
}
func check(_ what: String, _ ok: Bool)
{
    print(ok ? "ok" : "FAILED", what)
    if !ok { clear(); exit(1) }
}
func all(_ view: NSView) -> [NSView] { [view] + view.subviews.flatMap(all) }

clear()
check("has a sheet", view.hasConfigureSheet)
let host = NSWindow(contentRect: NSRect(x: 200, y: 200, width: 700, height: 600), styleMask: [.titled], backing: .buffered, defer: false)
host.isReleasedWhenClosed = false
host.orderFrontRegardless()

func open() -> NSWindow
{
    let sheet = view.configureSheet!
    host.beginSheet(sheet)
    return sheet
}
func find<T: NSView>(_ sheet: NSWindow, _ name: String, _: T.Type) -> T
{
    let found = all(sheet.contentView!).compactMap { $0 as? T }.first { $0.accessibilityLabel() == name || ($0 as? NSButton)?.title == name }
    check("finds \(name)", found != nil)
    return found!
}
func press(_ sheet: NSWindow, _ name: String) { find(sheet, name, NSButton.self).performClick(nil) }
func pick(_ sheet: NSWindow, _ name: String, _ title: String)
{
    let popup = find(sheet, name, NSPopUpButton.self)
    popup.selectItem(withTitle: title)
    popup.sendAction(popup.action, to: popup.target)
}
func picture(_ sheet: NSWindow, _ path: String)
{
    let content = sheet.contentView!
    for (name, look) in [("light", NSAppearance.Name.aqua), ("dark", .darkAqua)]
    {
        sheet.appearance = NSAppearance(named: look)
        content.layoutSubtreeIfNeeded()
        let image = content.bitmapImageRepForCachingDisplay(in: content.bounds)!
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: image)
        NSColor(white: name == "dark" ? 0.17 : 0.93, alpha: 1).setFill()
        content.bounds.fill()
        NSGraphicsContext.restoreGraphicsState()
        content.cacheDisplay(in: content.bounds, to: image)
        try! image.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: "\(path)-\(name).png"))
    }
    sheet.appearance = nil
}

let usual = "walls=2d+3d+follow+normal lines=2d+3d+follow+normal pipes=3d+follow+normal neon=2d+3d+follow+normal caves=2d+3d+follow+normal hedges=normal solve=every+route+shown build=animated+instant speed=0 longest=0 seed="

var sheet = open()
if CommandLine.arguments.count > 2 { picture(sheet, CommandLine.arguments[2]) }
press(sheet, "OK")
check("OK with nothing changed saves the defaults", stored() == usual)
check("the sheet has closed", sheet.sheetParent == nil)

sheet = open()
press(sheet, "Walls, 2D")
press(sheet, "Neon, Follow")
pick(sheet, "Lines, how often", "Off")
pick(sheet, "Hedges, how often", "Often")
press(sheet, "Answer only")
press(sheet, "Instant")
find(sheet, "Speed", NSSlider.self).integerValue = 2
pick(sheet, "Longest round", "2 minutes")
let seed = find(sheet, "Start seed", NSTextField.self)
seed.stringValue = "12x"
press(sheet, "OK")
check("a bad seed is refused", stored() == usual && sheet.sheetParent != nil)
if CommandLine.arguments.count > 2 { picture(sheet, CommandLine.arguments[2] + "-fault") }
seed.stringValue = " 1234 "
press(sheet, "OK")
let changed = "walls=3d+follow+normal lines=2d+3d+follow+off pipes=3d+follow+normal neon=2d+3d+normal caves=2d+3d+follow+normal hedges=often solve=every+route build=animated speed=2 longest=2 seed=1234"
check("changes are saved", stored() == changed)

sheet = open()
check("and shown again", seed.stringValue == "1234" && find(sheet, "Walls, 2D", NSButton.self).state == .off)
press(sheet, "Defaults")
press(sheet, "Cancel")
check("Cancel saves nothing", stored() == changed)

sheet = open()
press(sheet, "Walls, 3D")
press(sheet, "OK")
check("walls with neither 2D nor 3D are refused", stored() == changed)
press(sheet, "Defaults")
press(sheet, "OK")
check("Defaults brings back the usual", stored() == usual)

// A preview that is not on screen: the settings get a window of their own, each time.
let unseen = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 300, height: 190), styleMask: [.borderless], backing: .buffered, defer: false)
unseen.isReleasedWhenClosed = false
unseen.contentView = view
for time in 1...3
{
    let standIn = view.configureSheet!
    var ended = false
    host.beginSheet(standIn) { _ in ended = true }
    let alone = app.windows.first { $0.title == "MazieSaver2 Options" }!
    check("time \(time): opens alone", standIn != alone && alone.isVisible && alone.sheetParent == nil)
    let screen = NSScreen.main!.visibleFrame
    check("is on the screen", screen.contains(alone.frame))
    pick(alone, "Hedges, how often", time == 2 ? "Off" : "Rare")
    press(alone, "OK")
    RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.5))
    check("saves, closes and ends the sheet", stored()!.contains(time == 2 ? "hedges=off" : "hedges=rare") && !alone.isVisible && ended)
}
clear()
print("all passed")
