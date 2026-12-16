import AppKit
import SwiftTerm

// Each PTY has a stable slot. All entry points run on the AppKit thread.
// No Rust pointers are retained across calls.
@MainActor private var hosts: [Int:TerminalHost] = [:]

@MainActor private weak var deck: Deck?
@MainActor private final class Deck: NSView {
    var zoom = -1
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

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        let background = NSColor(srgbRed: 0.048, green: 0.093, blue: 0.121, alpha: 1)
        layer?.backgroundColor = background.cgColor
        terminal.nativeBackgroundColor = background
        terminal.nativeForegroundColor = NSColor(srgbRed: 0.90, green: 0.93, blue: 0.98, alpha: 1)
        terminal.terminalDelegate = self
        layer?.cornerRadius = 9
        layer?.borderColor = NSColor(srgbRed:0.18,green:0.76,blue:0.94,alpha:1).cgColor
        caption.font = .systemFont(ofSize: 13, weight: .semibold)
        caption.textColor = .init(srgbRed:0.47,green:0.87,blue:0.99,alpha:1)
        caption.lineBreakMode = .byTruncatingTail
        caption.frame = NSRect(x:12,y:bounds.height-27,width:bounds.width-24,height:20)
        caption.autoresizingMask = [.width,.minYMargin]
        addSubview(caption)
        terminal.frame = NSRect(x:9,y:5,width:bounds.width-18,height:bounds.height-38)
        terminal.autoresizingMask = [.width,.height]
        terminal.appearance = NSAppearance(named: .darkAqua)
        addSubview(terminal)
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
        NSLayoutConstraint.activate([
            board.leadingAnchor.constraint(equalTo:parent.leadingAnchor),
            board.trailingAnchor.constraint(equalTo:parent.trailingAnchor),
            board.topAnchor.constraint(equalTo:parent.topAnchor,constant:58),
            board.bottomAnchor.constraint(equalTo:parent.bottomAnchor)])
        parent.layoutSubtreeIfNeeded()
    }
    let host = TerminalHost(frame:board.bounds)
    host.caption.stringValue = "  \(slot+1)   /   " + String(cString:title)
    board.addSubview(host)
    hosts[slot] = host
    layoutDeck(-1,slot)
    return true
}
@MainActor @_cdecl("ths_layout")
public func layoutDeck(_ zoom:Int,_ focus:Int) {
    guard let board = deck else { return }
    let window = board.window
    if zoom == -2 { window?.makeFirstResponder(board.superview) }
    board.isHidden = zoom == -2
    board.zoom = zoom
    for (key,host) in hosts { host.isHidden = zoom >= 0 && key != zoom }
    board.needsLayout = true
    board.layoutSubtreeIfNeeded()
    if zoom != -2, let target = hosts[focus] { window?.makeFirstResponder(target.terminal) }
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
