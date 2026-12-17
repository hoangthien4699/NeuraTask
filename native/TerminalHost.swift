import AppKit
import SwiftTerm

// Each PTY has a stable slot. All entry points run on the AppKit thread.
// No Rust pointers are retained across calls.
@MainActor private var hosts: [Int:TerminalHost] = [:]

@MainActor private weak var deck: Deck?
@MainActor private var requestedZoom: Int?
@MainActor private final class Deck: NSView {
    var zoom = -1
    var trailingConstraint: NSLayoutConstraint?
    override func layout() {
        super.layout()
        let keys = hosts.keys.sorted().filter { zoom < 0 || zoom == $0 }
        let cols = keys.count > 1 ? 2 : 1
        let rows = keys.count > 2 ? 2 : 1
        let w = floor(bounds.width / CGFloat(cols)), h = floor(bounds.height / CGFloat(rows))
        for (index,key) in keys.enumerated() {
            let width = keys.count == 3 && index == 2 ? bounds.width : w
            hosts[key]?.frame = NSRect(x:CGFloat(index % cols)*w, y:bounds.height - CGFloat(index/cols+1)*h, width:width,height:h).insetBy(dx:2,dy:2)
        }
    }
}

@MainActor private final class TerminalHost: NSView, TerminalViewDelegate {
    let terminal = TerminalView(frame: NSRect(x: 0, y: 0, width: 760, height: 460),
                                font: .monospacedSystemFont(ofSize: 14, weight: .regular))
    var pending = Data()
    let caption = NSTextField(labelWithString: "")
    let contextPill = NSView()
    let context = NSTextField(labelWithString: "")
    let zoomButton = NSButton(title: "Phóng to", target: nil, action: nil)
    var slot = 0

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        let background = NSColor(srgbRed: 0.039, green: 0.067, blue: 0.102, alpha: 1)
        layer?.backgroundColor = background.cgColor
        terminal.nativeBackgroundColor = background
        terminal.nativeForegroundColor = NSColor(srgbRed: 0.90, green: 0.93, blue: 0.98, alpha: 1)
        terminal.terminalDelegate = self
        layer?.cornerRadius = 9
        layer?.borderColor = NSColor(srgbRed:0.18,green:0.76,blue:0.94,alpha:1).cgColor
        caption.font = .systemFont(ofSize: 13, weight: .semibold)
        caption.textColor = .init(srgbRed:0.47,green:0.87,blue:0.99,alpha:1)
        caption.lineBreakMode = .byTruncatingTail
        caption.frame = NSRect(x:12,y:bounds.height-27,width:103,height:20)
        caption.autoresizingMask = [.minYMargin]
        addSubview(caption)
        contextPill.wantsLayer = true
        contextPill.layer?.cornerRadius = 9
        contextPill.layer?.backgroundColor = NSColor.white.withAlphaComponent(0.10).cgColor
        context.font = .monospacedSystemFont(ofSize: 11, weight: .medium)
        context.textColor = NSColor(srgbRed: 0.73, green: 0.90, blue: 0.99, alpha: 1)
        context.lineBreakMode = .byTruncatingTail
        contextPill.addSubview(context)
        addSubview(contextPill)
        zoomButton.target = self
        zoomButton.action = #selector(toggleZoom)
        zoomButton.bezelStyle = .inline
        zoomButton.appearance = NSAppearance(named: .darkAqua)
        zoomButton.frame = NSRect(x: bounds.width - 98, y: bounds.height - 29, width: 86, height: 24)
        zoomButton.autoresizingMask = [.minXMargin, .minYMargin]
        addSubview(zoomButton)
        terminal.frame = NSRect(x:9,y:5,width:bounds.width-18,height:bounds.height-38)
        terminal.autoresizingMask = [.width,.height]
        terminal.appearance = NSAppearance(named: .darkAqua)
        addSubview(terminal)
    }
    override func layout() {
        super.layout()
        let width = min(max(0, bounds.width - 212), context.fittingSize.width + 16)
        contextPill.frame = NSRect(x: 113, y: bounds.height - 27, width: width, height: 18)
        context.frame = NSRect(x: 8, y: 1, width: max(0, width - 16), height: 16)
        contextPill.isHidden = context.stringValue.isEmpty || width < 26
    }

    @objc private func toggleZoom() {
        requestedZoom = deck?.zoom == slot ? -1 : slot
    }

    required init?(coder: NSCoder) { nil }
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if window?.firstResponder === terminal && event.modifierFlags.intersection([.command,.option,.control]) == .command {
            switch event.charactersIgnoringModifiers {
            case "c": terminal.copy(self)
            case "v": terminal.paste(self)
            case "0": terminal.resetFontSize()
            case "+", "=", "-":
                let delta: CGFloat = event.charactersIgnoringModifiers == "-" ? -1 : 1
                terminal.font = .monospacedSystemFont(ofSize: min(30,max(10,terminal.font.pointSize + delta)),weight: .regular)
            default: return super.performKeyEquivalent(with: event)
            }
            return true
        }
        return super.performKeyEquivalent(with: event)
    }
    func send(source: TerminalView, data: ArraySlice<UInt8>) { pending.append(contentsOf: data) }
    func scrolled(source: TerminalView, position: Double) {}
    func setTerminalTitle(source: TerminalView, title: String) {}
    func sizeChanged(source: TerminalView, newCols: Int, newRows: Int) {}
    func hostCurrentDirectoryUpdate(source: TerminalView, directory: String?) {}
    func clipboardCopy(source: TerminalView, content: Data) {}
    func clipboardRead(source: TerminalView) -> Data? { nil }
    func iTermContent(source: TerminalView, content: ArraySlice<UInt8>) {}
    func rangeChanged(source: TerminalView, startY: Int, endY: Int) {}
}

@MainActor @_cdecl("ths_mount")
public func mount(_ ptr: UnsafeMutableRawPointer, _ slot:Int, _ title:UnsafePointer<CChar>) -> Bool {
    let parent = Unmanaged<NSView>.fromOpaque(ptr).takeUnretainedValue()
    guard parent.window != nil, hosts[slot] == nil else { return false }
    let board = deck ?? Deck(frame:parent.bounds)
    if deck == nil {
        parent.addSubview(board)
        deck = board
        board.translatesAutoresizingMaskIntoConstraints = false
        let trailing = board.trailingAnchor.constraint(equalTo: parent.trailingAnchor)
        board.trailingConstraint = trailing
        NSLayoutConstraint.activate([
            board.leadingAnchor.constraint(equalTo: parent.leadingAnchor),
            trailing,
            board.topAnchor.constraint(equalTo: parent.topAnchor, constant: 110),
            board.bottomAnchor.constraint(equalTo: parent.bottomAnchor, constant: -34)])
        parent.layoutSubtreeIfNeeded()
    }
    let host = TerminalHost(frame:board.bounds)
    host.slot = slot
    host.caption.stringValue = "\(slot+1) / SwiftTerm"
    host.context.stringValue = String(cString: title)
    host.context.toolTip = host.context.stringValue
    board.addSubview(host)
    hosts[slot] = host
    layoutDeck(-1,slot)
    return true
}
@MainActor @_cdecl("ths_reserve_drawer")
public func reserveDrawer(_ width: Double) {
    guard let board = deck else { return }
    board.trailingConstraint?.constant = -width
    board.superview?.layoutSubtreeIfNeeded()
}

@MainActor private final class GlassBackdrop: NSVisualEffectView {
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}

@available(macOS 26.0, *)
@MainActor private final class LiquidWorkSurface: NSView {
    private let blur = NSVisualEffectView()
    private let atmosphere = NSView()
    private let washes = (0..<4).map { _ in CAGradientLayer() }
    private let rims = (0..<4).map { _ in CAGradientLayer() }
    private let shell = NSGlassEffectView()
    private let rail = NSGlassEffectView()
    private let toolbar = NSGlassEffectView()
    private let footer = NSGlassEffectView()

    override init(frame: NSRect) {
        super.init(frame: frame)
        blur.material = .underWindowBackground
        blur.blendingMode = .behindWindow
        blur.state = .active
        addSubview(blur)
        atmosphere.wantsLayer = true
        addSubview(atmosphere)
        for wash in washes {
            wash.type = .radial
            wash.startPoint = CGPoint(x: 0.5, y: 0.5)
            wash.endPoint = CGPoint(x: 1, y: 1)
            wash.locations = [0, 0.46, 1]
            atmosphere.layer?.addSublayer(wash)
        }
        for (surface, radius) in [(shell, 22.0), (rail, 17.0), (toolbar, 19.0), (footer, 15.0)] {
            surface.cornerRadius = radius
            surface.style = .clear
            addSubview(surface)
        }
        wantsLayer = true
        for rim in rims {
            rim.startPoint = CGPoint(x: 0, y: 1)
            rim.endPoint = CGPoint(x: 1, y: 0)
            rim.locations = [0, 0.24, 1]
            rim.mask = CAShapeLayer()
            layer?.addSublayer(rim)
        }
    }

    required init?(coder: NSCoder) { nil }

    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        needsLayout = true
    }

    override func layout() {
        super.layout()
        let w = bounds.width
        let h = bounds.height
        let dark = effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
        let base = dark ? NSColor(srgbRed: 0.039, green: 0.063, blue: 0.098, alpha: 0.95)
                        : NSColor(srgbRed: 0.933, green: 0.957, blue: 0.976, alpha: 0.88)
        let colors = [
            NSColor(srgbRed: 0.220, green: 0.741, blue: 0.973, alpha: 0.24),
            NSColor(srgbRed: dark ? 0.506 : 0.388, green: dark ? 0.549 : 0.400, blue: 0.973, alpha: dark ? 0.20 : 0.16),
            NSColor(srgbRed: dark ? 0.176 : 0.078, green: dark ? 0.831 : 0.722, blue: dark ? 0.749 : 0.651, alpha: dark ? 0.16 : 0.18),
            NSColor(srgbRed: 0.055, green: 0.647, blue: 0.914, alpha: dark ? 0.18 : 0.16),
        ]
        let positions = [CGPoint(x: 0.14, y: 0.88), CGPoint(x: 0.86, y: 0.84),
                         CGPoint(x: 0.76, y: 0.12), CGPoint(x: 0.20, y: 0.15)]
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        blur.frame = bounds
        atmosphere.frame = bounds
        atmosphere.layer?.backgroundColor = base.cgColor
        for (index, wash) in washes.enumerated() {
            wash.frame = CGRect(x: w * (positions[index].x - 0.65),
                                y: h * (positions[index].y - 0.8), width: w * 1.3, height: h * 1.6)
            wash.colors = [colors[index].cgColor, colors[index].withAlphaComponent(dark ? 0.11 : 0.09).cgColor,
                           colors[index].withAlphaComponent(0).cgColor]
        }
        shell.frame = bounds.insetBy(dx: 4, dy: 3)
        rail.frame = NSRect(x: 9, y: 39, width: min(330, max(238, w * 0.28)) - 13, height: max(0, h - 95))
        toolbar.frame = NSRect(x: 9, y: max(0, h - 48), width: max(0, w - 18), height: 43)
        footer.frame = NSRect(x: 9, y: 4, width: max(0, w - 18), height: 28)
        let neutral = dark ? NSColor(srgbRed: 0.118, green: 0.173, blue: 0.259, alpha: 1) : NSColor.white
        shell.tintColor = neutral.withAlphaComponent(dark ? 0.38 : 0.18)
        rail.tintColor = neutral.withAlphaComponent(dark ? 0.28 : 0.22)
        toolbar.tintColor = neutral.withAlphaComponent(dark ? 0.32 : 0.25)
        footer.tintColor = neutral.withAlphaComponent(dark ? 0.32 : 0.24)
        for (rim, surface) in zip(rims, [shell, rail, toolbar, footer]) {
            rim.frame = surface.frame
            rim.colors = [NSColor.white.withAlphaComponent(dark ? 0.24 : 0.72).cgColor,
                          NSColor.white.withAlphaComponent(dark ? 0.14 : 0.45).cgColor,
                          NSColor.white.withAlphaComponent(dark ? 0.05 : 0.08).cgColor]
            if let mask = rim.mask as? CAShapeLayer {
                mask.frame = rim.bounds
                mask.path = CGPath(roundedRect: rim.bounds.insetBy(dx: 0.75, dy: 0.75),
                                   cornerWidth: surface.cornerRadius, cornerHeight: surface.cornerRadius, transform: nil)
                mask.lineWidth = 1.5
                mask.strokeColor = NSColor.white.cgColor
                mask.fillColor = nil
            }
        }
        CATransaction.commit()
    }
}

@MainActor @_cdecl("ths_install_glass")
public func installGlass(_ ptr: UnsafeMutableRawPointer, _ dark: Bool) -> Bool {
    setWindowAppearance(ptr, dark)
    let target = Unmanaged<NSView>.fromOpaque(ptr).takeUnretainedValue()
    guard let parent = target.superview, target.window != nil,
          !NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency else { return false }
    let material: NSView
    if #available(macOS 26.0, *) {
        material = LiquidWorkSurface(frame: target.frame)
    } else {
        let fallback = GlassBackdrop(frame: target.frame)
        fallback.material = .underWindowBackground
        fallback.blendingMode = .behindWindow
        fallback.state = .active
        material = fallback
    }
    material.autoresizingMask = [.width, .height]
    parent.addSubview(material, positioned: .below, relativeTo: target)
    return true
}

@MainActor @_cdecl("ths_window_appearance")
public func setWindowAppearance(_ ptr: UnsafeMutableRawPointer, _ dark: Bool) {
    let target = Unmanaged<NSView>.fromOpaque(ptr).takeUnretainedValue()
    target.window?.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
    // The toolbar already carries the product title. Keep the native titlebar for window controls.
    target.window?.titleVisibility = .hidden
}

@MainActor @_cdecl("ths_dark_mode")
public func systemDarkMode() -> Bool {
    NSApplication.shared.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
}

@MainActor @_cdecl("ths_reduce_motion")
public func systemReduceMotion() -> Bool {
    NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
}

@MainActor @_cdecl("ths_layout")
public func layoutDeck(_ zoom:Int,_ focus:Int) {
    guard let board = deck else { return }
    let window = board.window
    if zoom == -2 { window?.makeFirstResponder(board.superview) }
    board.isHidden = zoom == -2
    board.zoom = zoom
    for (key,host) in hosts {
        host.isHidden = zoom >= 0 && key != zoom
        host.zoomButton.title = zoom == key ? "Thu lưới" : "Phóng to"
    }
    board.needsLayout = true
    board.layoutSubtreeIfNeeded()
    if zoom != -2, let target = hosts[focus] { window?.makeFirstResponder(target.terminal) }
}
@MainActor @_cdecl("ths_take_zoom")
public func takeZoom() -> Int {
    defer { requestedZoom = nil }
    return requestedZoom ?? -2
}

@MainActor @_cdecl("ths_unmount")
public func unmount(_ slot:Int) {
    guard let host = hosts.removeValue(forKey:slot) else { return }
    if host.window?.firstResponder === host.terminal { host.window?.makeFirstResponder(deck?.superview) }
    host.terminal.terminalDelegate = nil
    host.removeFromSuperview()
    if hosts.isEmpty { deck?.removeFromSuperview() }
}
@MainActor @_cdecl("ths_feed")
public func feed(_ slot:Int, _ bytes: UnsafePointer<UInt8>, _ length: Int) {
    hosts[slot]?.terminal.feed(byteArray: Array(UnsafeBufferPointer(start: bytes,count: length))[...])
}
@MainActor @_cdecl("ths_drain")
public func drain(_ slot:Int, _ bytes: UnsafeMutablePointer<UInt8>, _ capacity: Int, _ grid: UnsafeMutablePointer<UInt16>) -> Int {
    guard let host = hosts[slot] else {return 0}
    let border:CGFloat = host.window?.firstResponder === host.terminal ? 2 : 0
    if host.layer?.borderWidth != border {host.layer?.borderWidth = border}
    let dimensions = host.terminal.terminalDimensions
    grid[0] = UInt16(clamping: dimensions.rows)
    grid[1] = UInt16(clamping: dimensions.cols)
    let count = min(capacity,host.pending.count)
    if count > 0 {
        host.pending.copyBytes(to: bytes,count: count)
        host.pending.removeFirst(count)
    }
    return count
}

#if DEBUG
@MainActor private var smokeSent = Set<Int>()
@MainActor @_cdecl("ths_smoke")
public func smoke() -> Bool {
    guard let slot=hosts.keys.max(), let host = hosts[slot], let window = host.window, window.firstResponder === host.terminal else { return false }
    let rows = host.terminal.terminalDimensions.rows
    let output = host.terminal.visibleRowsText(0..<rows).joined(separator:"\n")
    if CommandLine.arguments.contains("--check-embedded-claude") {
        let text = output.lowercased()
        return ["trust", "claude code", "safety check", "welcome"].contains(where: text.contains)
            && host.bounds.width > 700 && host.bounds.height > 400
    }
    if !smokeSent.contains(slot) && output.contains("READY") {
        smokeSent.insert(slot)
        host.terminal.insertText("Tiếng Việt",replacementRange: NSRange(location:NSNotFound,length:0))
        host.terminal.insertText("\r",replacementRange: NSRange(location:NSNotFound,length:0))
    }
    guard output.contains("Confirmed: Tiếng Việt") else {return false}
    for (key,item) in hosts {
        if item.isHidden || item.bounds.width < 350 || item.bounds.height < 210 {return false}
        if hosts.contains(where: { $0.key != key && $0.value.frame.intersects(item.frame) }) {return false}
    }
    return true
}
#endif

// Keep the notification above the avatar available to iced.
@MainActor private var petMonitor: Any?
@MainActor @_cdecl("ths_pet_drag")
public func petDrag(_ ptr: UnsafeMutableRawPointer?) {
    if let old = petMonitor { NSEvent.removeMonitor(old); petMonitor = nil }
    guard let ptr, let panel = Unmanaged<NSView>.fromOpaque(ptr).takeUnretainedValue().window else { return }
    let key = "THSPetOrigin"
    if let saved = UserDefaults.standard.string(forKey: key) {
        let rect = NSRect(origin: NSPointFromString(saved), size: panel.frame.size)
        if NSScreen.screens.contains(where: { $0.visibleFrame.contains(rect) }) {
            panel.setFrameOrigin(rect.origin)
        }
    }
    var start: NSPoint?
    var origin = NSPoint.zero
    var dragged = false
    petMonitor = NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .leftMouseDragged, .leftMouseUp]) { [weak panel] event in
        guard let panel, event.window === panel else { return event }
        let p = panel.convertPoint(toScreen: event.locationInWindow)
        if event.type == .leftMouseDown {
            start = event.locationInWindow.y <= 94 ? p : nil
            origin = panel.frame.origin
            dragged = false
        } else if let anchor = start {
            if event.type == .leftMouseUp {
                start = nil
                if dragged {
                    UserDefaults.standard.set(NSStringFromPoint(panel.frame.origin), forKey: key)
                    return nil
                }
            } else {
                let dx = p.x - anchor.x, dy = p.y - anchor.y
                if dragged || hypot(dx, dy) >= 4 {
                    dragged = true
                    var pos = NSPoint(x: origin.x + dx, y: origin.y + dy)
                    if let screen = NSScreen.screens.first(where: { $0.frame.contains(p) }) {
                        let r = screen.visibleFrame
                        pos.x = max(r.minX, min(pos.x, r.maxX - panel.frame.width))
                        pos.y = max(r.minY, min(pos.y, r.maxY - panel.frame.height))
                    }
                    panel.setFrameOrigin(pos)
                    return nil
                }
            }
        }
        return event
    }
}
