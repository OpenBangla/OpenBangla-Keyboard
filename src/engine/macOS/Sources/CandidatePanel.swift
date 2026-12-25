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
    enum Style {
        static let cornerRadius: CGFloat = 8
        /// Gap between the caret line and the panel.
        static let caretGap: CGFloat = 4
    }

    private let back = NSVisualEffectView()
    private let candidateView = CandidateView()

    /// The controller that last showed the panel; receives mouse selections.
    weak var inputController: OpenBanglaIMKInputController?

    private var caretRect: NSRect = .zero
    private var clientAppearance: NSAppearance?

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
    /// - Parameter appearance: the client's appearance (light/dark); nil falls
    ///   back to our own app's appearance.
    func update(candidates: [String], highlighted: Int, vertical: Bool,
                caretRect: NSRect?, appearance: NSAppearance? = nil) {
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
        clientAppearance = appearance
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
        // Follow the client window's light/dark mode.
        appearance = clientAppearance ?? NSApp.effectiveAppearance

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
        rect.origin.x = caretRect.minX - CandidateView.Style.inset - CandidateView.Style.leadingPadding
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
        /// Space between the panel edge and the items (flush, like Apple's panel).
        static let inset: CGFloat = 0
        /// Item padding, measured from Apple's Bangla – Transliteration panel.
        /// The text sits high: there is more room below it than above.
        static let leadingPadding: CGFloat = 6
        static let trailingPadding: CGFloat = 8
        static let topPadding: CGFloat = 7
        static let bottomPadding: CGFloat = 10
        /// Gap between adjacent items.
        static let itemGap: CGFloat = 0
        static let minItemWidth: CGFloat = 28
        static let font = NSFont.systemFont(ofSize: 16)
        /// The small index number before each candidate.
        static let labelFont = NSFont.systemFont(ofSize: 9)
        static let labelGap: CGFloat = 6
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
    private var labelSizes: [NSSize] = []
    /// Width of the label column; the widest label in vertical layout.
    private var labelColumnWidths: [CGFloat] = []
    private var trackingArea: NSTrackingArea?

    override var isFlipped: Bool { true }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    /// Compute item rects and return the size of the whole panel.
    func layoutItems() -> NSSize {
        textSizes = candidates.map { measure(attributed($0, color: .labelColor)) }
        labelSizes = candidates.indices.map { measure(label($0, color: .secondaryLabelColor)) }

        let lineHeight = ceil(Style.font.ascender - Style.font.descender + Style.font.leading)
        let textHeight = max(lineHeight, textSizes.map { $0.height }.max() ?? 0)
        let itemHeight = textHeight + Style.topPadding + Style.bottomPadding

        itemRects = []
        if vertical {
            // One label column for all rows so the candidates line up.
            let column = labelSizes.map { $0.width }.max() ?? 0
            labelColumnWidths = Array(repeating: column, count: candidates.count)
            let itemWidth = max(Style.minItemWidth,
                                Style.leadingPadding + Style.trailingPadding + column + Style.labelGap
                                    + (textSizes.map { $0.width }.max() ?? 0))
            var y = Style.inset
            for _ in candidates {
                itemRects.append(NSRect(x: Style.inset, y: y, width: itemWidth, height: itemHeight))
                y += itemHeight + Style.itemGap
            }
            return NSSize(width: itemWidth + Style.inset * 2,
                          height: y - Style.itemGap + Style.inset)
        } else {
            labelColumnWidths = labelSizes.map { $0.width }
            var x = Style.inset
            for (i, size) in textSizes.enumerated() {
                let width = max(Style.minItemWidth,
                                Style.leadingPadding + Style.trailingPadding + labelColumnWidths[i] + Style.labelGap + size.width)
                itemRects.append(NSRect(x: x, y: Style.inset, width: width, height: itemHeight))
                x += width + Style.itemGap
            }
            return NSSize(width: x - Style.itemGap + Style.inset,
                          height: itemHeight + Style.inset * 2)
        }
    }

    override func draw(_ dirtyRect: NSRect) {
        // The background's mask doesn't apply to this view, so clip to the same
        // rounded shape or a highlighted first/last item squares off the corner.
        NSBezierPath(roundedRect: bounds,
                     xRadius: CandidatePanel.Style.cornerRadius,
                     yRadius: CandidatePanel.Style.cornerRadius).addClip()
        for (i, candidate) in candidates.enumerated() where i < itemRects.count {
            let rect = itemRects[i]
            var textColor = NSColor.labelColor
            var labelColor = NSColor.secondaryLabelColor

            // Full-bleed highlight; the panel's rounded mask clips the outer corners.
            if i == highlighted {
                NSColor.selectedContentBackgroundColor.setFill()
                rect.fill()
                textColor = .alternateSelectedControlTextColor
                labelColor = .alternateSelectedControlTextColor
            } else if i == hovered {
                NSColor.quaternaryLabelColor.setFill()
                rect.fill()
            }

            let textSize = textSizes[i]
            let textOrigin = NSPoint(x: rect.minX + Style.leadingPadding + labelColumnWidths[i] + Style.labelGap,
                                     y: rect.minY + Style.topPadding)
            attributed(candidate, color: textColor)
                .draw(with: NSRect(origin: textOrigin, size: textSize),
                      options: [.usesLineFragmentOrigin, .usesFontLeading])

            // Vertically centred in the item, like Apple's panel (measured: the
            // number's centre is the panel's centre; the text sits higher).
            let labelSize = labelSizes[i]
            let label = self.label(i, color: labelColor)
            let labelOrigin = NSPoint(x: rect.minX + Style.leadingPadding,
                                      y: rect.minY + (rect.height - labelSize.height) / 2)
            label
                .draw(with: NSRect(origin: labelOrigin, size: labelSize),
                      options: [.usesLineFragmentOrigin, .usesFontLeading])
        }
    }

    private func measure(_ string: NSAttributedString) -> NSSize {
        let rect = string.boundingRect(with: NSSize(width: CGFloat.greatestFiniteMagnitude,
                                                    height: CGFloat.greatestFiniteMagnitude),
                                       options: [.usesLineFragmentOrigin, .usesFontLeading])
        return NSSize(width: ceil(rect.width), height: ceil(rect.height))
    }

    private func label(_ index: Int, color: NSColor) -> NSAttributedString {
        NSAttributedString(string: "\(index + 1)",
                           attributes: [.font: Style.labelFont, .foregroundColor: color])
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
