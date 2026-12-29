// The sheet for the Options button in System Settings. What the settings mean, their
// defaults and what is wrong with them all come from Rust: this only shows them.

import ScreenSaver

enum Settings
{
    private static let key = "settings"

    // A new object each time, as another process may have changed them.
    private static var defaults: ScreenSaverDefaults?
    {
        let id = Bundle(for: SettingsSheet.self).bundleIdentifier ?? "uk.co.globbits.MazieSaver2"
        return ScreenSaverDefaults(forModuleWithName: id)
    }

    // As saved, or empty for the defaults.
    static var stored: String
    {
        get
        {
            let d = defaults
            d?.synchronize()
            return d?.string(forKey: key) ?? ""
        }
        set
        {
            let d = defaults
            d?.set(newValue, forKey: key)
            d?.synchronize()
        }
    }

    // Every part by name, each with its words.
    static func parts(_ text: String) -> [String: [String]]
    {
        let full = String(cString: mazie_settings(text))
        var parts: [String: [String]] = [:]
        for part in full.split(separator: " ")
        {
            let pair = part.split(separator: "=", omittingEmptySubsequences: false)
            parts[String(pair[0])] = pair[1].split(separator: "+").map(String.init)
        }
        return parts
    }

    static func fault(_ text: String) -> String?
    {
        mazie_settings_fault(text).map { String(cString: $0) }
    }
}

final class SettingsSheet: NSObject
{
    let window = NSWindow(contentRect: .zero, styleMask: [.titled], backing: .buffered, defer: true)
    private let saved: () -> Void
    // Given to macOS as the sheet while the settings are in a window of their own. It
    // must be ended as a sheet is, or Options does nothing the next time.
    private var standIns: [NSWindow] = []

    // Tick boxes by the part they belong to, each with its word in the text.
    private var ticks: [String: [(word: String, button: NSButton)]] = [:]
    private var often: [String: NSPopUpButton] = [:]
    private let speed = NSSlider(value: 0, minValue: -4, maxValue: 4, target: nil, action: nil)
    private let longest = NSPopUpButton()
    private let seed = NSTextField()
    private let fault = NSTextField(wrappingLabelWithString: "")

    private static let styles = ["walls", "lines", "pipes", "neon", "caves"]
    private static let looks = [("2d", "2D"), ("3d", "3D"), ("follow", "Follow")]
    private static let amounts = [("off", "Off"), ("rare", "Rare"), ("normal", "Normal"), ("often", "Often")]
    private static let limits = [("0", "No limit"), ("1", "1 minute"), ("2", "2 minutes"), ("5", "5 minutes")]

    init(saved: @escaping () -> Void)
    {
        self.saved = saved
        super.init()
        window.isReleasedWhenClosed = false
        window.title = "MazieSaver2 Options"
        build()
    }

    private func tick(_ part: String, _ word: String, _ title: String, says: String? = nil) -> NSButton
    {
        let button = NSButton(checkboxWithTitle: title, target: self, action: #selector(changed))
        button.setAccessibilityLabel(says ?? title)
        ticks[part, default: []].append((word, button))
        return button
    }

    private func menu(_ popup: NSPopUpButton, _ choices: [(String, String)], says: String) -> NSPopUpButton
    {
        for (word, title) in choices
        {
            popup.addItem(withTitle: title)
            popup.lastItem?.representedObject = word
        }
        popup.target = self
        popup.action = #selector(changed)
        popup.setAccessibilityLabel(says)
        return popup
    }

    private func amount(_ part: String, _ name: String) -> NSPopUpButton
    {
        let popup = menu(NSPopUpButton(), Self.amounts, says: "\(name), how often")
        often[part] = popup
        return popup
    }

    private func row(_ views: [NSView]) -> NSStackView
    {
        let stack = NSStackView(views: views)
        stack.spacing = 12
        return stack
    }

    private func build()
    {
        let label = { (text: String) in NSTextField(labelWithString: text) }
        let heading = { (text: String) -> NSTextField in
            let field = label(text)
            field.textColor = .secondaryLabelColor
            return field
        }

        let table = NSGridView(views: [[NSGridCell.emptyContentView, heading("2D"), heading("3D"), heading("Follow"), heading("How often")]])
        for style in Self.styles
        {
            let name = style.capitalized
            var cells: [NSView] = [label(name)]
            for (word, title) in Self.looks
            {
                // There are no flat pipes.
                let none = style == "pipes" && word == "2d"
                cells.append(none ? heading("–") : tick(style, word, "", says: "\(name), \(title)"))
            }
            cells.append(amount(style, name))
            table.addRow(with: cells)
        }
        let blank = NSGridCell.emptyContentView
        table.addRow(with: [label("Hedges"), blank, blank, blank, amount("hedges", "Hedges")])
        for column in 1...3 { table.column(at: column).xPlacement = .center; table.column(at: column).width = 52 }
        table.column(at: 0).width = 90
        table.rowSpacing = 7
        table.rowAlignment = .firstBaseline

        speed.numberOfTickMarks = 9
        speed.allowsTickMarkValuesOnly = true
        speed.setAccessibilityLabel("Speed")
        speed.widthAnchor.constraint(equalToConstant: 170).isActive = true
        seed.placeholderString = "Random"
        seed.setAccessibilityLabel("Start seed")
        seed.delegate = self
        seed.widthAnchor.constraint(equalToConstant: 170).isActive = true

        let form = NSGridView(views: [
            [label("Solve"), row([tick("solve", "every", "Search"), tick("solve", "route", "Route"), tick("solve", "shown", "Answer only")])],
            [label("Build"), row([tick("build", "animated", "Animated"), tick("build", "instant", "Instant")])],
            [label("Speed"), row([heading("Slow"), speed, heading("Fast")])],
            [label("Longest round"), menu(longest, Self.limits, says: "Longest round")],
            [label("Start seed"), seed],
        ])
        form.column(at: 0).width = 90
        form.rowSpacing = 10
        form.rowAlignment = .none
        for i in 0..<form.numberOfRows { form.row(at: i).yPlacement = .center }

        fault.textColor = .systemRed

        let reset = NSButton(title: "Defaults", target: self, action: #selector(useDefaults))
        let cancel = NSButton(title: "Cancel", target: self, action: #selector(close))
        cancel.keyEquivalent = "\u{1b}"
        let ok = NSButton(title: "OK", target: self, action: #selector(accept))
        ok.keyEquivalent = "\r"
        let buttons = NSStackView()
        buttons.addView(reset, in: .leading)
        buttons.addView(cancel, in: .trailing)
        buttons.addView(ok, in: .trailing)

        let line = NSBox()
        line.boxType = .separator
        let all = NSStackView(views: [table, line, form, fault, buttons])
        all.orientation = .vertical
        all.alignment = .leading
        all.spacing = 14
        all.edgeInsets = NSEdgeInsets(top: 20, left: 20, bottom: 20, right: 20)
        all.translatesAutoresizingMaskIntoConstraints = false
        let content = NSView()
        content.addSubview(all)
        NSLayoutConstraint.activate([
            all.topAnchor.constraint(equalTo: content.topAnchor), all.bottomAnchor.constraint(equalTo: content.bottomAnchor),
            all.leadingAnchor.constraint(equalTo: content.leadingAnchor), all.trailingAnchor.constraint(equalTo: content.trailingAnchor),
            content.widthAnchor.constraint(equalToConstant: 440),
        ])
        for wide in [line, fault, buttons] as [NSView]
        {
            wide.widthAnchor.constraint(equalTo: all.widthAnchor, constant: -40).isActive = true
        }
        window.contentView = content
    }

    // Show what is saved.
    func load() { show(Settings.stored) }

    private func show(_ text: String)
    {
        let parts = Settings.parts(text)
        let choose = { (popup: NSPopUpButton, words: [String]) in
            popup.select(popup.itemArray.first { words.contains($0.representedObject as? String ?? "") })
        }
        for (part, list) in ticks
        {
            for (word, button) in list { button.state = parts[part]?.contains(word) == true ? .on : .off }
        }
        for (part, popup) in often { choose(popup, parts[part] ?? []) }
        choose(longest, parts["longest"] ?? [])
        speed.integerValue = Int(parts["speed"]?.first ?? "") ?? 0
        seed.stringValue = parts["seed"]?.first ?? ""
        changed()
    }

    // The settings as now shown.
    private var text: String
    {
        let word = { (popup: NSPopUpButton) in popup.selectedItem?.representedObject as? String ?? "" }
        var parts: [String: [String]] = [:]
        for (part, list) in ticks { parts[part] = list.filter { $0.button.state == .on }.map { $0.word } }
        for (part, popup) in often { parts[part, default: []].append(word(popup)) }
        parts["speed"] = [String(speed.integerValue)]
        parts["longest"] = [word(longest)]
        parts["seed"] = [seedText]
        return parts.map { "\($0.key)=\($0.value.joined(separator: "+"))" }.joined(separator: " ")
    }

    private var seedText: String { seed.stringValue.trimmingCharacters(in: .whitespaces) }

    @objc private func changed()
    {
        for style in Self.styles
        {
            let on = often[style]?.indexOfSelectedItem != 0
            // Pipes are always 3D.
            for (word, button) in ticks[style] ?? [] { button.isEnabled = on && !(style == "pipes" && word == "3d") }
        }
        fault.stringValue = ""
        fault.isHidden = true
        fit()
    }

    private func fit()
    {
        guard let content = window.contentView else { return }
        content.layoutSubtreeIfNeeded()
        let size = content.fittingSize
        if size == content.frame.size { return }
        // Grows downwards.
        var frame = window.frameRect(forContentRect: NSRect(origin: .zero, size: size))
        frame.origin = NSPoint(x: window.frame.minX, y: window.frame.maxY - frame.height)
        window.setFrame(frame, display: true)
    }

    @objc private func useDefaults() { show("") }

    @objc private func accept()
    {
        let badSeed = seedText.isEmpty || UInt64(seedText) != nil
            ? nil : "The start seed is a whole number, or empty for random."
        if let wrong = badSeed ?? Settings.fault(text)
        {
            fault.stringValue = wrong
            fault.isHidden = false
            fit()
            return
        }
        Settings.stored = String(cString: mazie_settings(text))
        saved()
        close()
    }

    // Show the settings in a window of their own, and return a sheet for macOS.
    func openAlone() -> NSWindow
    {
        let standIn = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1, height: 1), styleMask: [.borderless], backing: .buffered, defer: false)
        standIn.isReleasedWhenClosed = false
        standIn.alphaValue = 0
        standIns.append(standIn)
        let over = Self.settingsFrame() ?? NSScreen.main?.visibleFrame ?? .zero
        let size = window.frame.size
        window.setFrameOrigin(NSPoint(x: (over.midX - size.width / 2).rounded(), y: (over.midY - size.height / 2).rounded()))
        window.level = .floating
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        return standIn
    }

    // Nothing if they are not in a window of their own.
    func closeAlone()
    {
        if !standIns.isEmpty { close() }
    }

    // Where the front window of System Settings is.
    private static func settingsFrame() -> NSRect?
    {
        let apps = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.systempreferences")
        let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]]
        guard let id = apps.first?.processIdentifier, let screen = NSScreen.screens.first else { return nil }
        for entry in list ?? [] where entry[kCGWindowOwnerPID as String] as? pid_t == id
        {
            guard let bounds = entry[kCGWindowBounds as String] as? NSDictionary,
                  let rect = CGRect(dictionaryRepresentation: bounds), rect.height > 200 else { continue }
            // Counted from the top there, and from the bottom here.
            return NSRect(x: rect.minX, y: screen.frame.maxY - rect.maxY, width: rect.width, height: rect.height)
        }
        return nil
    }

    @objc private func close()
    {
        for standIn in standIns
        {
            if let parent = standIn.sheetParent { parent.endSheet(standIn) }
            standIn.orderOut(nil)
        }
        standIns = []
        if let parent = window.sheetParent { parent.endSheet(window) }
        else { window.orderOut(nil) }
    }
}

extension SettingsSheet: NSTextFieldDelegate
{
    func controlTextDidChange(_ notification: Notification) { changed() }
}
