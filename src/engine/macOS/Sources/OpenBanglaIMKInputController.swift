//
//  OpenBanglaIMKInputController.swift
//  OpenBangla
//
//  Created by Brett Gutstein on 5/1/20.
//  Copyright © 2020 Brett Gutstein. All rights reserved.
//  Copyright © 2025 OpenBangla. All rights reserved.
//

import InputMethodKit

class OpenBanglaIMKInputController: IMKInputController {

    // fields and constructor

    private static let digitChars: Set<Character> = ["0", "1", "2" ,"3", "4", "5", "6", "7", "8", "9"]

    private var _originalString: String = "" // what the user typed
    private var _composedString: String = "" // currently selected transliteration candidate
    private var _candidates: [String] = [] // list of candidates to choose from
    private var _selectedCandidateIndex: UInt = 0
    private var _ritiSuggestion: RitiSuggestion? = nil
    private var _lastCaretRect: NSRect? = nil // last valid caret rect reported by the client
    private var _compositionStartCaret: NSRect? = nil // caret captured before the composition began
    private var _compositionFallbackRect: NSRect? = nil // frozen fallback anchor for this composition
    private var _compositionCaret: NSRect? = nil // valid caret found during this composition

    // handle system events

    // called once per client the first time it gets focus
    override init!(server: IMKServer!, delegate: Any!, client inputClient: Any!) {
        openbanglaLog(logLevel: .VERBOSE, "client \(String(describing: inputClient))")
        super.init(server: server, delegate: delegate, client: inputClient)
    }

    // called when the client loses focus
    override func deactivateServer(_ sender: Any!) {
        openbanglaLog(logLevel: .VERBOSE, "client \(String(describing: sender))")
        candidatePanel.hide()
        commitComposition(sender)
    }

    // called when the panels owned by the input method should be hidden
    override func hidePalettes() {
        candidatePanel.hide()
        super.hidePalettes()
    }

    // called when the client gains focus
    override func activateServer(_ sender: Any!) {
        openbanglaLog(logLevel: .VERBOSE, "client \(String(describing: sender))")
        _lastCaretRect = nil
    }

    // generate inputmethod menu and handle user clicks
    override func menu() -> NSMenu! {
        openbanglaLog(logLevel: .VERBOSE, "")
        let menu = NSMenu()
        menu.addItem(NSMenuItem(title: "About", action: #selector(showAboutPanel(_:)), keyEquivalent: ""))
        return menu
    }

    @objc private func showAboutPanel(_ sender: Any) {
        openbanglaLog(logLevel: .VERBOSE, "")

        let github = NSMutableAttributedString(string: "https://github.com/OpenBangla/OpenBangla-Keyboard")
        github.addAttribute(.link, value: "https://github.com/OpenBangla/OpenBangla-Keyboard",
                            range: NSRange(location: 0, length: github.length))

        let website = NSMutableAttributedString(string: "https://openbangla.org")
        website.addAttribute(.link, value: "https://openbangla.org",
                             range: NSRange(location: 0, length: website.length))

        let credits = NSMutableAttributedString(string:"")
        credits.append(github)
        credits.append(NSMutableAttributedString(string: "\n"))
        credits.append(website)

        let paragraphStyle = NSMutableParagraphStyle()
        paragraphStyle.alignment = .center
        credits.addAttribute(.paragraphStyle, value: paragraphStyle,
                             range: NSRange(location: 0, length: credits.length))

        // setting the activation policy and calling activate() doesn't
        // make our app visible on the dock or make a blank window appear,
        // but it allows our about panel to display in front of other apps
        NSApp.setActivationPolicy(.accessory)
        NSApp.activate(ignoringOtherApps: true)
        NSApp.orderFrontStandardAboutPanel(options: [ .credits : credits ])
    }

    // getters

    // called to obtain the composed string
    override func composedString(_ sender: Any!) -> Any! {
        //openbanglaLog("")
        return self._composedString
    }

    // called to obtain the original string
    override func originalString(_ sender: Any!) -> NSAttributedString! {
        //openbanglaLog("")
        return NSAttributedString(string: self._originalString)
    }

    // helper functions

    // convert Int representing a Unicode character to a Character
    private func toChar(_ unicodeInt: Int) -> Character {
        return Character(UnicodeScalar(unicodeInt) ?? UnicodeScalar(0))
    }

    // handle deficiencies in the swift API: untyped senders should cast successfully
    private func downcastSender(_ sender: Any!) -> (IMKTextInput & IMKUnicodeTextInput) {
        guard let downcast = sender as? (IMKTextInput & IMKUnicodeTextInput) else {
            openbanglaLog("sender '\(String(describing: sender))' did not downcast, trying client()")
            return client() as! (IMKTextInput & IMKUnicodeTextInput)
        }
        return downcast
    }

    // insert marked text at the cursor
    private func writeMarkToClient(_ client: (IMKTextInput & IMKUnicodeTextInput),_ string: String) {
        openbanglaLog(logLevel: .VERBOSE, "writeMarkToClient - '\(string)'")
        client.setMarkedText(string,
                             selectionRange: NSMakeRange((string as NSString).length, 0), // caret at end
                             replacementRange: NSMakeRange(NSNotFound, NSNotFound))
    }

    // insert text at the cursor, overwriting marked text that may be there
    private func writeTextToClient(_ client: (IMKTextInput & IMKUnicodeTextInput),_ string: String) {
        openbanglaLog(logLevel: .VERBOSE, "writeTextToClient = '\(string)'")
        client.insertText(string, replacementRange: NSMakeRange(NSNotFound, NSNotFound))
    }

    // output to client

    // commit the current transliteration
    override func commitComposition(_ sender: Any!) {
        openbanglaLog(logLevel: .VERBOSE, "composed string '\(String(describing: self._composedString))'")

        writeTextToClient(downcastSender(sender), self._composedString)
        
        if !self._candidates.isEmpty {
            riti.commitCandidate(at: self._selectedCandidateIndex)
        } else {
            riti.finishInputSession()
        }
        candidatePanel.hide()

        resetState()
    }

    // commit the text typed by the user (English / roman characters) and end the composition
    private func commitTypedText(_ sender: Any!) {
        guard let suggestion = self._ritiSuggestion, !suggestion.isLonely else {
            commitComposition(sender)
            return
        }

        openbanglaLog(logLevel: .VERBOSE, "typed text '\(suggestion.typedText)'")

        writeTextToClient(downcastSender(sender), suggestion.typedText)
        riti.finishInputSession()
        candidatePanel.hide()
        resetState()
    }

    private func resetState() {
        self._originalString = ""
        self._composedString = ""
        self._candidates = []
        self._selectedCandidateIndex = 0
        self._ritiSuggestion = nil
        clearCompositionAnchors()
    }

    private func clearCompositionAnchors() {
        self._compositionStartCaret = nil
        self._compositionFallbackRect = nil
        self._compositionCaret = nil
    }

    // take over the state of a new suggestion from riti
    private func apply(_ suggestion: RitiSuggestion) {
        self._ritiSuggestion = suggestion

        if !suggestion.isLonely {
            self._candidates = suggestion.suggestions
            if self._candidates.isEmpty {
                self._selectedCandidateIndex = 0
            } else {
                self._selectedCandidateIndex = min(suggestion.previouslySelectedIndex,
                                                   UInt(self._candidates.count - 1))
            }
            if settings.ansiEncoding {
                self._originalString = suggestion.preEditText(at: 0)
            } else {
                self._originalString = suggestion.auxiliaryText
            }
            self._composedString = suggestion.preEditText(at: self._selectedCandidateIndex)
        } else {
            self._originalString = suggestion.preEditText(at: 0)
            self._composedString = suggestion.preEditText(at: 0)
            self._candidates = []
            self._selectedCandidateIndex = 0
        }
    }

    // move the candidate selection by `delta`, wrapping around
    private func moveSelection(by delta: Int) {
        guard !self._candidates.isEmpty, let suggestion = self._ritiSuggestion else { return }
        let count = self._candidates.count
        let target = ((Int(self._selectedCandidateIndex) + delta) % count + count) % count

        self._selectedCandidateIndex = UInt(target)
        self._composedString = suggestion.preEditText(at: self._selectedCandidateIndex)
        candidatePanel.setHighlighted(target)
        // the inline text follows the selection, like the ibus preedit
        writeMarkToClient(downcastSender(self.client()), self._composedString)
    }

    // caret position

    // is `rect` a usable caret rect in screen coordinates?
    private func isValidCaretRect(_ rect: NSRect) -> Bool {
        let parts = [rect.origin.x, rect.origin.y, rect.size.width, rect.size.height]
        // reject NaN/inf and denormal garbage (e.g. 1.6e-314 from broken proxies)
        for v in parts where !v.isFinite || (v != 0 && abs(v) < 0.01) {
            return false
        }
        guard rect.size.height > 0 && rect.size.height <= 200,
              rect.size.width >= 0 && rect.size.width <= 2000 else { return false }
        // many clients report .zero when they can't answer
        guard rect.origin != .zero else { return false }
        // the caret must actually be on a screen (Google Docs in Firefox reports
        // its hidden input element ~10000px above the viewport)
        return NSScreen.screens.contains { $0.frame.insetBy(dx: -2, dy: -2).contains(rect.origin) }
    }

    private func attributesRect(_ client: (IMKTextInput & IMKUnicodeTextInput)) -> NSRect {
        var lineRect = NSRect.zero
        client.attributes(forCharacterIndex: 0, lineHeightRectangle: &lineRect)
        return lineRect
    }

    // capture the caret before the composition starts (before setMarkedText).
    // some clients (Google Docs in Chrome, see mozkey #305) report a correct
    // caret only while there is no marked text.
    private func captureCompositionStartCaret(_ client: (IMKTextInput & IMKUnicodeTextInput)) {
        let lineRect = attributesRect(client)
        let selectedRange = client.selectedRange()
        var selRect = NSRect.zero
        if selectedRange.location != NSNotFound {
            selRect = client.firstRect(forCharacterRange: selectedRange, actualRange: nil)
        }
        openbanglaLog(logLevel: .VERBOSE, "caret pre-composition '\(client.bundleIdentifier() ?? "")': attributes = \(lineRect), firstRect(selected \(selectedRange)) = \(selRect)")

        if isValidCaretRect(lineRect) {
            _compositionStartCaret = lineRect
            _lastCaretRect = lineRect
        } else if isValidCaretRect(selRect) {
            _compositionStartCaret = selRect
        } else {
            _compositionStartCaret = nil
        }
    }

    // mozkey's rule: is the composition-time rect implausibly far from the
    // caret where the composition started? a one-line wrap is not "far".
    private func isFar(_ rect: NSRect, from start: NSRect) -> Bool {
        let lineHeight = max(start.height, rect.height, 1)
        let dx = abs(rect.minX - start.minX)
        let dy = abs(rect.minY - start.minY)
        if dy > lineHeight * 2 { return true }
        return dy <= lineHeight / 2 && dx > lineHeight * 2
    }

    // query the caret rect of the composition, using the same character indices
    // as Apple's InputMethodKit positioners
    // (-[IMKUICandidateWindowPositionController inlineFrameWithClient:] and
    // -[IMKCandidateWindowPositioning inlineFrameWithClient:]): index 0, the last
    // marked character, and the character before the caret. index 0 is preferred
    // when valid so the panel stays anchored at the start of the word.
    private func queryCompositionRect(_ client: (IMKTextInput & IMKUnicodeTextInput), _ tag: String) -> NSRect? {
        let app = client.bundleIdentifier() ?? ""
        var indices: [Int] = [0]
        let markedRange = client.markedRange()
        if markedRange.location != NSNotFound && markedRange.length > 0 {
            indices.append(markedRange.length - 1)
            let selectedRange = client.selectedRange()
            if selectedRange.location != NSNotFound {
                indices.append(max(selectedRange.location + selectedRange.length, 1) - 1)
            }
        }
        var seen = Set<Int>()
        for index in indices where seen.insert(index).inserted {
            var rect = NSRect.zero
            client.attributes(forCharacterIndex: index, lineHeightRectangle: &rect)
            let valid = isValidCaretRect(rect)
            let far = valid && _compositionStartCaret.map { isFar(rect, from: $0) } == true
            openbanglaLog(logLevel: .VERBOSE, "caret '\(app)' [\(tag)]: attributes(\(index)) = \(rect) valid=\(valid) far=\(far) marked=\(markedRange)")
            if valid && !far {
                _lastCaretRect = rect
                _compositionCaret = rect
                return rect
            }
        }
        return nil
    }

    // find the caret line rect (screen coordinates) for the candidate panel.
    //
    // IMPORTANT: this never queries the client. InputMethodKit's client wrapper
    // (_IPMDServerClientWrapperLegacy) caches attributesForCharacterIndex:
    // results per index, and -setMarkedText_Cache: keeps the index-0 entry valid
    // while the new marked text has the old one as a prefix. a query made right
    // after setMarkedText, before an asynchronous client (Firefox) has laid out
    // the composition, therefore poisons the cache with a stale rect for the
    // rest of the composition. queries are only made before setMarkedText (see
    // updateComposition and captureCompositionStartCaret), matching what Apple's
    // own input methods end up doing.
    private func caretRect(_ client: (IMKTextInput & IMKUnicodeTextInput)) -> NSRect {
        let app = client.bundleIdentifier() ?? ""

        // 1. composition rect queried before the latest setMarkedText
        if let rect = _compositionCaret {
            openbanglaLog(logLevel: .VERBOSE, "caret '\(app)': using composition caret \(rect)")
            return rect
        }

        // 2. caret captured before the composition started
        if let start = _compositionStartCaret {
            openbanglaLog(logLevel: .VERBOSE, "caret '\(app)': using pre-composition caret \(start)")
            return start
        }

        // 3. last valid caret from this client
        if let last = _lastCaretRect {
            openbanglaLog(logLevel: .VERBOSE, "caret '\(app)': using last valid caret \(last)")
            return last
        }

        // 4. mouse location, captured once and frozen for this composition so
        //    the panel doesn't follow the pointer
        if _compositionFallbackRect == nil {
            let mouse = NSEvent.mouseLocation
            _compositionFallbackRect = NSRect(x: mouse.x, y: mouse.y - 18, width: 1, height: 18)
        }
        openbanglaLog(logLevel: .VERBOSE, "caret '\(app)': no usable caret, using frozen mouse fallback \(_compositionFallbackRect!)")
        return _compositionFallbackRect!
    }

    // show/refresh the candidate panel at the caret
    private func showCandidatePanel() {
        let client = downcastSender(self.client())
        candidatePanel.inputController = self
        candidatePanel.update(candidates: self._candidates,
                              highlighted: Int(self._selectedCandidateIndex),
                              vertical: !settings.candidateWinHorizontal,
                              caretRect: caretRect(client),
                              appearance: clientAppearance(client),
                              auxiliaryText: self._ritiSuggestion?.auxiliaryText)
    }

    /// The client view's appearance (its light/dark mode). Not part of the public IMKTextInput protocol,
    /// but IMK's client proxy (_IPMDServerClientWrapper*) implements it and
    /// fetches the NSAppearance from the client over XPC (cached per session).
    private func clientAppearance(_ client: Any) -> NSAppearance? {
        let object = client as AnyObject
        for name in ["viewEffectiveAppearance", "windowEffectiveAppearance"] {
            let selector = NSSelectorFromString(name)
            guard object.responds(to: selector),
                  let appearance = object.perform(selector)?.takeUnretainedValue() as? NSAppearance
            else { continue }
            openbanglaLog(logLevel: .VERBOSE, "client appearance (\(name)): \(appearance.name.rawValue) \(appearance)")
            return appearance
        }
        return nil
    }

    // update mark/candidates for the current transliteration
    override func updateComposition() {
        openbanglaLog(logLevel: .VERBOSE, "original string '\(self._originalString))'")

        let client = downcastSender(self.client())
        // the marked text already on screen has been laid out by now; query its
        // position before replacing it (Apple's IMEs effectively do the same)
        let marked = client.markedRange()
        if marked.location != NSNotFound && marked.length > 0 {
            _ = queryCompositionRect(client, "pre-mark")
        }

        // inline: the selected candidate (the typed text is shown in the panel)
        writeMarkToClient(client, self._composedString)

        if self._candidates.isEmpty {
            candidatePanel.hide()
        } else {
            showCandidatePanel()
        }
    }

    // cancel the current transliteration
    override func cancelComposition() {
        openbanglaLog(logLevel: .VERBOSE, "")

        writeMarkToClient(downcastSender(self.client()), "")
        
        if riti.hasOngoingInputSession {
            riti.finishInputSession()
        }

        self._originalString = ""
        self._composedString = ""
        self._candidates = []
        self._selectedCandidateIndex = 0
        self._ritiSuggestion = nil
        clearCompositionAnchors()

        candidatePanel.hide()
    }

    // input from candidate panel

    // user clicked a candidate in the panel
    func panelDidSelect(index: Int) {
        openbanglaLog(logLevel: .VERBOSE, "selection at index \(index)")
        guard let suggestion = self._ritiSuggestion, index >= 0, index < self._candidates.count else { return }

        self._selectedCandidateIndex = UInt(index)
        self._composedString = suggestion.preEditText(at: self._selectedCandidateIndex)
        commitComposition(self.client())
        writeTextToClient(downcastSender(self.client()), " ")
    }

    // input from client

    // handle user actions
    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        openbanglaLog(logLevel: .VERBOSE, "handle() event '\(String(describing: event))'")
        switch event.type {
        case .keyDown: return handleKeyDown(event, downcastSender(sender))
        default: return false
        }
    }

    // handle user keypress
    private func handleKeyDown(_ event: NSEvent, _ sender: (IMKTextInput & IMKUnicodeTextInput)) -> Bool {
        // openbanglaLog("")
        let keyCode = event.keyCode
        let altgr = event.modifierFlags.contains(.option)
        let shift = event.modifierFlags.contains(.shift)
        
        openbanglaLog(logLevel: .VERBOSE, "Keypress event - keycode: \(keyCode) - alt: \(altgr) shift: \(shift)")
        
        if !riti.hasOngoingInputSession {
            settings.update()
            riti.updateEngine()
            // no marked text yet: this is the last moment some clients still
            // report the real caret position
            captureCompositionStartCaret(sender)
        }
        
        // Space and Enter key
        if keyCode == 49 || keyCode == 36 {
            if riti.hasOngoingInputSession {
                // Shift + Space commits the typed English text when the preview window is shown.
                if keyCode == 49 && shift && riti.shiftSpaceCommitEnglish
                    && self._ritiSuggestion?.isLonely == false {
                    commitTypedText(sender)
                } else {
                    commitComposition(sender)
                }
            }
            
            return false
        }
        
        let charcount = event.characters?.count
        if charcount != 1 {
            openbanglaLog("unexpected charcount \(String(describing: charcount))")
            return false
        }
        
        let char = event.characters!.first!
        openbanglaLog(logLevel: .VERBOSE, "Keypress event - keychar: '\(char)'")

        // if a command sequence was not handled by the application, ignore it
        // We capture the Backspace (delete) key
        if event.modifierFlags.contains(.command) && keyCode != 51  {
            return false
        }
        

        if riti.hasOngoingInputSession {
            // Arrow and Tab keys, as in the ibus engine: they move the selection
            // only while the candidate panel is shown, and the arrows only along
            // the panel's axis. Otherwise commit and let the app handle the key.
            let horizontal = settings.candidateWinHorizontal
            var step: Int? = nil
            var navigates = false
            switch char {
            case toChar(NSLeftArrowFunctionKey):  step = -1; navigates = horizontal
            case toChar(NSRightArrowFunctionKey): step = 1;  navigates = horizontal
            case toChar(NSUpArrowFunctionKey):    step = -1; navigates = !horizontal
            case toChar(NSDownArrowFunctionKey):  step = 1;  navigates = !horizontal
            case "\t":                            step = 1;  navigates = true
            default: break
            }

            if let step = step {
                let hasCandidates = self._ritiSuggestion?.isLonely == false && !self._candidates.isEmpty
                if navigates && hasCandidates {
                    openbanglaLog(logLevel: .VERBOSE, "Navigating the candidate panel - char: '\(char)'")
                    moveSelection(by: step)
                    return true
                }
                commitComposition(sender)
                return false

            // backspace is straightforward
            } else if char == toChar(NSBackspaceCharacter) {
                let update = riti.backspace(ctrl: event.modifierFlags.contains(.command))

                if !update.isEmpty {
                    apply(update)
                    updateComposition()
                } else {
                    cancelComposition()
                }
                
                return true
            }
        }
        
        var keycode: UInt16? = nil
        
        if let code = charToKeycode(char, macKeycode: keyCode) {
            keycode = code
        } else if altgr {
            if let code = macKeycodeToKeycode(keyCode, shift: shift) {
                keycode = code
            } else {
                openbanglaLog(logLevel: .ALWAYS_PRINT, "Unexpected AltGr mode keycode, rejecting keypress")
                return false
            }
        } else {
            openbanglaLog(logLevel: .ALWAYS_PRINT, "Unexpected keycode, rejecting keypress")
            return false
        }
        
        var modifiers: UInt8 = 0
        
        if altgr {
            modifiers |= 1 << 1; // MODIFIER_ALT_GR
        }
        
        if shift {
            modifiers |= 1 << 0 // MODIFIER_SHIFT
        }
        
        let suggestion = riti.getSuggestion(forKey: keycode!, modifier: modifiers, selection: UInt8(self._selectedCandidateIndex))
        
        if !suggestion.isEmpty {
            apply(suggestion)
            updateComposition()
            return true
        } else {
            // Corner case: When old style kar typing is enabled, a lonely suggestion and an empty
            // suggestion is not distinguishable. So we accept the key event if a input session
            // is ongoing.
            return riti.hasOngoingInputSession
        }
    }
}
