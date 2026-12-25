//
//  CandidatePanel.swift
//  OpenBangla
//
//  Copyright © 2026 OpenBangla. All rights reserved.
//
//  A custom candidate panel replacing IMKCandidates, modelled after Squirrel's
//  SquirrelPanel: a borderless, non-activating NSPanel placed under the start of
//  the composition and clamped to the screen.
//

import AppKit

final class CandidatePanel: NSPanel {
    private enum Style {
        static let cornerRadius: CGFloat = 8
        /// Gap between the caret line and the panel.
        static let caretGap: CGFloat = 4
    }

    private let back = NSVisualEffectView()
    private let candidateView = CandidateView()

    /// The controller that last showed the panel; receives mouse selections.
    weak var inputController: OpenBanglaIMKInputController?

    private var caretRect: NSRect = .zero

    init() {
        super.init(contentRect: .zero,
                   styleMask: [.nonactivatingPanel, .borderless],
                   backing: .buffered,
                   defer: true)

        // Same level Squirrel uses: above full-screen apps and the menu bar.
        level = NSWindow.Level(Int(CGShieldingWindowLevel()))
        isOpaque = false
        backgroundColor = .clear
        hasShadow = true
        hidesOnDeactivate = false
        becomesKeyOnlyIfNeeded = true
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle, .stationary]

        back.blendingMode = .behindWindow
        back.material = .popover
        back.state = .active
        back.maskImage = CandidatePanel.roundedMask(radius: Style.cornerRadius)

        let root = NSView()
        root.addSubview(back)
        root.addSubview(candidateView)
        contentView = root

        candidateView.onSelect = { [weak self] index in
            self?.inputController?.panelDidSelect(index: index)
        }
    }

    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }

    // MARK: - Public API

    /// Refresh the candidates and show the panel.
    /// - Parameter caretRect: caret line rect in screen coordinates. When nil the
    ///   panel keeps its current position.
    func update(candidates: [String], highlighted: Int, vertical: Bool, caretRect: NSRect?) {
        guard !candidates.isEmpty else {
            hide()
            return
        }

        candidateView.candidates = candidates
        candidateView.highlighted = highlighted
        candidateView.vertical = vertical
        candidateView.hovered = nil

        if let rect = caretRect {
            self.caretRect = rect
        }
        layoutAndShow()
    }

    /// Change the highlighted candidate without moving the panel.
    func setHighlighted(_ index: Int) {
        candidateView.highlighted = index
        candidateView.needsDisplay = true
    }

    func hide() {
        candidateView.hovered = nil
        orderOut(nil)
    }

    // MARK: - Layout

    private func layoutAndShow() {
        appearance = NSApp.effectiveAppearance

        let size = candidateView.layoutItems()
        place(size: size)

        let bounds = NSRect(origin: .zero, size: size)
        back.frame = bounds
        candidateView.frame = bounds
        candidateView.needsDisplay = true

        invalidateShadow()
        orderFront(nil)
    }

    /// Squirrel's placement: below the caret line, flipped above it when there is
    /// no room below, then clamped to the screen.
    private func place(size: NSSize) {
        let screenRect = screenFrame(for: caretRect)
        var rect = NSRect(origin: .zero, size: size)

        // Align the first candidate's text with the caret.
        rect.origin.x = caretRect.minX - CandidateView.Style.inset - CandidateView.Style.itemPadding
        rect.origin.y = caretRect.minY - Style.caretGap - size.height

        if rect.minY < screenRect.minY {
            rect.origin.y = caretRect.maxY + Style.caretGap
        }
        if rect.maxX > screenRect.maxX { rect.origin.x = screenRect.maxX - rect.width }
        if rect.minX < screenRect.minX { rect.origin.x = screenRect.minX }
        if rect.maxY > screenRect.maxY { rect.origin.y = screenRect.maxY - rect.height }
        if rect.minY < screenRect.minY { rect.origin.y = screenRect.minY }

        setFrame(rect, display: true)
    }

    private func screenFrame(for rect: NSRect) -> NSRect {
        let point = NSPoint(x: rect.minX, y: rect.minY)
        for screen in NSScreen.screens where screen.frame.contains(point) {
            return screen.frame
        }
        for screen in NSScreen.screens where screen.frame.intersects(rect) {
            return screen.frame
        }
        return (NSScreen.main ?? NSScreen.screens.first)?.frame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
    }

    private static func roundedMask(radius: CGFloat) -> NSImage {
        let edge = radius * 2 + 1
        let image = NSImage(size: NSSize(width: edge, height: edge), flipped: false) { rect in
            NSColor.black.setFill()
            NSBezierPath(roundedRect: rect, xRadius: radius, yRadius: radius).fill()
            return true
        }
        image.capInsets = NSEdgeInsets(top: radius, left: radius, bottom: radius, right: radius)
        image.resizingMode = .stretch
        return image
    }
}

// MARK: - CandidateView

private final class CandidateView: NSView {
    enum Style {
        /// Space between the panel edge and the item pills.
        static let inset: CGFloat = 4
        /// Horizontal padding inside each item pill.
        static let itemPadding: CGFloat = 8
        /// Vertical padding inside each item pill.
        static let itemVPadding: CGFloat = 3
        /// Gap between adjacent items.
        static let itemGap: CGFloat = 2
        static let pillRadius: CGFloat = 5
        static let minItemWidth: CGFloat = 28
        static let font = NSFont.systemFont(ofSize: 16)
    }

    var candidates: [String] = []
    var highlighted: Int = 0
    var vertical: Bool = false
    var hovered: Int? {
        didSet { if hovered != oldValue { needsDisplay = true } }
    }
    var onSelect: ((Int) -> Void)?

    private var itemRects: [NSRect] = []
    private var textSizes: [NSSize] = []
    private var trackingArea: NSTrackingArea?

    override var isFlipped: Bool { true }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    /// Compute item rects and return the size of the whole panel.
    func layoutItems() -> NSSize {
        textSizes = candidates.map { candidate in
            let rect = attributed(candidate, color: .labelColor)
                .boundingRect(with: NSSize(width: CGFloat.greatestFiniteMagnitude,
                                           height: CGFloat.greatestFiniteMagnitude),
                              options: [.usesLineFragmentOrigin, .usesFontLeading])
            return NSSize(width: ceil(rect.width), height: ceil(rect.height))
        }

        let lineHeight = ceil(Style.font.ascender - Style.font.descender + Style.font.leading)
        let textHeight = max(lineHeight, textSizes.map { $0.height }.max() ?? 0)
        let itemHeight = textHeight + Style.itemVPadding * 2

        itemRects = []
        if vertical {
            let itemWidth = max(Style.minItemWidth,
                                (textSizes.map { $0.width }.max() ?? 0) + Style.itemPadding * 2)
            var y = Style.inset
            for _ in candidates {
                itemRects.append(NSRect(x: Style.inset, y: y, width: itemWidth, height: itemHeight))
                y += itemHeight + Style.itemGap
            }
            return NSSize(width: itemWidth + Style.inset * 2,
                          height: y - Style.itemGap + Style.inset)
        } else {
            var x = Style.inset
            for size in textSizes {
                let width = max(Style.minItemWidth, size.width + Style.itemPadding * 2)
                itemRects.append(NSRect(x: x, y: Style.inset, width: width, height: itemHeight))
                x += width + Style.itemGap
            }
            return NSSize(width: x - Style.itemGap + Style.inset,
                          height: itemHeight + Style.inset * 2)
        }
    }

    override func draw(_ dirtyRect: NSRect) {
        for (i, candidate) in candidates.enumerated() where i < itemRects.count {
            let rect = itemRects[i]
            var textColor = NSColor.labelColor

            if i == highlighted {
                NSColor.selectedContentBackgroundColor.setFill()
                NSBezierPath(roundedRect: rect, xRadius: Style.pillRadius, yRadius: Style.pillRadius).fill()
                textColor = .alternateSelectedControlTextColor
            } else if i == hovered {
                NSColor.quaternaryLabelColor.setFill()
                NSBezierPath(roundedRect: rect, xRadius: Style.pillRadius, yRadius: Style.pillRadius).fill()
            }

            let size = textSizes[i]
            let origin = NSPoint(x: rect.minX + (rect.width - size.width) / 2,
                                 y: rect.minY + (rect.height - size.height) / 2)
            attributed(candidate, color: textColor)
                .draw(with: NSRect(origin: origin, size: size),
                      options: [.usesLineFragmentOrigin, .usesFontLeading])
        }
    }

    private func attributed(_ text: String, color: NSColor) -> NSAttributedString {
        NSAttributedString(string: text, attributes: [.font: Style.font, .foregroundColor: color])
    }

    // MARK: - Mouse

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let area = trackingArea {
            removeTrackingArea(area)
        }
        let area = NSTrackingArea(rect: .zero,
                                  options: [.mouseEnteredAndExited, .mouseMoved, .activeAlways, .inVisibleRect],
                                  owner: self, userInfo: nil)
        addTrackingArea(area)
        trackingArea = area
    }

    private func index(at event: NSEvent) -> Int? {
        let point = convert(event.locationInWindow, from: nil)
        return itemRects.firstIndex { $0.contains(point) }
    }

    override func mouseMoved(with event: NSEvent) {
        hovered = index(at: event)
    }

    override func mouseEntered(with event: NSEvent) {
        hovered = index(at: event)
    }

    override func mouseExited(with event: NSEvent) {
        hovered = nil
    }

    override func mouseDown(with event: NSEvent) {
        // Swallow so the click doesn't go anywhere else; selection happens on mouse up.
    }

    override func mouseUp(with event: NSEvent) {
        if let index = index(at: event), index < candidates.count {
            onSelect?(index)
        }
    }
}
