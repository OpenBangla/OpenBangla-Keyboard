/*
 *  OpenBangla Keyboard
 *  Copyright (C) 2015-2020 Muhammad Mominul Huque <mominul2082@gmail.com>
 *
 *  This program is free software: you can redistribute it and/or modify
 *  it under the terms of the GNU General Public License as published by
 *  the Free Software Foundation, either version 3 of the License, or
 *  (at your option) any later version.
 *
 *  This program is distributed in the hope that it will be useful,
 *  but WITHOUT ANY WARRANTY; without even the implied warranty of
 *  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 *  GNU General Public License for more details.
 *
 *  You should have received a copy of the GNU General Public License
 *  along with this program.  If not, see <http://www.gnu.org/licenses/>.
 */

// Rust engine state ported from src/engine/ibus/main.cpp.

use riti::{config::Config, context::RitiContext, suggestion::Suggestion};

use crate::ibus::keycode::{
    map_key, map_modifiers, CONTROL_MASK, KEY_ALT_L, KEY_ALT_R, KEY_BACKSPACE, KEY_CONTROL_L,
    KEY_CONTROL_R, KEY_DOWN, KEY_ISO_LEVEL3_SHIFT, KEY_KP_ENTER, KEY_LEFT, KEY_META_L, KEY_META_R,
    KEY_RETURN, KEY_RIGHT, KEY_SHIFT_L, KEY_SHIFT_R, KEY_SPACE, KEY_TAB, KEY_UP, RELEASE_MASK,
};

/// The result of processing one key event.
///
/// `handled` is the iBus return value. `commit` contains text that the iBus
/// adapter must commit; a key can commit text while remaining unhandled, as
/// the legacy Space and navigation keys do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyAction {
    pub handled: bool,
    pub commit: Option<String>,
}

pub struct Engine {
    context: RitiContext,
    config: Config,
    suggestion: Suggestion,
    selected_index: usize,
    alt_gr: bool,
    candidate_horizontal: bool,
    enter_closes_preview: bool,
}

impl Engine {
    pub fn new(config: Config) -> Engine {
        let context = RitiContext::new_with_config(&config);
        Engine {
            context,
            config,
            suggestion: Suggestion::empty(),
            selected_index: 0,
            alt_gr: false,
            // These are the defaults in Settings. The iBus adapter can update
            // them when the corresponding settings change.
            candidate_horizontal: true,
            enter_closes_preview: false,
        }
    }

    /// Update the configuration used when the next input session starts.
    pub fn update_config(&mut self, config: Config) {
        self.config = config;
        if !self.context.ongoing_input_session() {
            self.context.update_engine(&self.config);
        }
    }

    pub fn set_candidate_horizontal(&mut self, horizontal: bool) {
        self.candidate_horizontal = horizontal;
    }

    pub fn set_enter_closes_preview(&mut self, closes: bool) {
        self.enter_closes_preview = closes;
    }

    pub fn handle_key(&mut self, keyval: u32, state: u32) -> KeyAction {
        // Key releases must never reach riti or commit a composition. Right
        // Alt is tracked separately because its release clears AltGr state.
        if state & RELEASE_MASK != 0 {
            if keyval == KEY_ALT_R || keyval == KEY_ISO_LEVEL3_SHIFT {
                self.alt_gr = false;
            }
            return KeyAction {
                handled: false,
                commit: None,
            };
        }

        if !self.context.ongoing_input_session() {
            self.context.update_engine(&self.config);
        }

        match keyval {
            KEY_BACKSPACE => {
                if !self.context.ongoing_input_session() {
                    return KeyAction {
                        handled: false,
                        commit: None,
                    };
                }
                let suggestion = self.context.backspace_event(state & CONTROL_MASK != 0);
                self.set_suggestion(suggestion);
                if self.suggestion.is_empty() {
                    self.reset();
                }
                return KeyAction {
                    handled: true,
                    commit: None,
                };
            }
            KEY_RETURN => {
                if !self.context.ongoing_input_session() {
                    return KeyAction {
                        handled: false,
                        commit: None,
                    };
                }
                let commit = self.commit();
                return KeyAction {
                    handled: self.enter_closes_preview,
                    commit,
                };
            }
            KEY_SPACE | KEY_KP_ENTER => {
                if !self.context.ongoing_input_session() {
                    return KeyAction {
                        handled: false,
                        commit: None,
                    };
                }
                let commit = self.commit();
                return KeyAction {
                    handled: false,
                    commit,
                };
            }
            KEY_RIGHT | KEY_LEFT => {
                if !self.context.ongoing_input_session() {
                    return KeyAction {
                        handled: false,
                        commit: None,
                    };
                }
                if self.candidate_horizontal && !self.suggestion.is_lonely() {
                    self.move_selection(keyval == KEY_RIGHT);
                    return KeyAction {
                        handled: true,
                        commit: None,
                    };
                }
                let commit = self.commit();
                return KeyAction {
                    handled: false,
                    commit,
                };
            }
            KEY_UP | KEY_DOWN => {
                if !self.context.ongoing_input_session() {
                    return KeyAction {
                        handled: false,
                        commit: None,
                    };
                }
                if !self.candidate_horizontal && !self.suggestion.is_lonely() {
                    self.move_selection(keyval == KEY_DOWN);
                    return KeyAction {
                        handled: true,
                        commit: None,
                    };
                }
                let commit = self.commit();
                return KeyAction {
                    handled: false,
                    commit,
                };
            }
            KEY_TAB => {
                if !self.context.ongoing_input_session() {
                    return KeyAction {
                        handled: false,
                        commit: None,
                    };
                }
                if !self.suggestion.is_lonely() {
                    self.move_selection(true);
                    return KeyAction {
                        handled: true,
                        commit: None,
                    };
                }
                let commit = self.commit();
                return KeyAction {
                    handled: false,
                    commit,
                };
            }
            KEY_ALT_R | KEY_ISO_LEVEL3_SHIFT => {
                self.alt_gr = true;
                return KeyAction {
                    handled: self.context.ongoing_input_session(),
                    commit: None,
                };
            }
            KEY_SHIFT_L | KEY_SHIFT_R | KEY_CONTROL_L | KEY_CONTROL_R | KEY_ALT_L | KEY_META_L
            | KEY_META_R => {
                return KeyAction {
                    handled: self.context.ongoing_input_session(),
                    commit: None,
                };
            }
            _ => {}
        }

        let modifiers = map_modifiers(state, self.alt_gr);
        let key = map_key(keyval);
        if key.is_none() || modifiers.is_rejected() {
            if self.context.ongoing_input_session() {
                let commit = self.commit();
                return KeyAction {
                    handled: false,
                    commit,
                };
            }
            return KeyAction {
                handled: false,
                commit: None,
            };
        }

        let suggestion = self.context.get_suggestion_for_key(
            key.unwrap(),
            modifiers.rito_bits(),
            self.selected_index as u8,
        );
        self.set_suggestion(suggestion);
        KeyAction {
            handled: !self.suggestion.is_empty(),
            commit: None,
        }
    }

    /// Commit the candidate at `index` and end the current input session.
    ///
    /// iBus candidate clicks supply an index directly. Invalid indices leave
    /// the current composition untouched.
    pub fn commit_candidate(&mut self, index: usize) -> Option<String> {
        if self.suggestion.is_empty() {
            return None;
        }
        let len = if self.suggestion.is_lonely() {
            1
        } else {
            self.suggestion.len()
        };
        if index >= len {
            return None;
        }

        let text = self.suggestion.get_pre_edit_text(index);
        self.context.candidate_committed(index);
        self.reset();
        Some(text)
    }

    /// Commit the selected candidate and end the current input session.
    pub fn commit(&mut self) -> Option<String> {
        if self.suggestion.is_empty() {
            if self.context.ongoing_input_session() {
                self.context.candidate_committed(0);
            }
            self.reset();
            return None;
        }

        let index = if self.suggestion.is_lonely() {
            0
        } else {
            self.selected_index
        };
        let text = self.suggestion.get_pre_edit_text(index);
        self.context.candidate_committed(index);
        self.reset();
        Some(text)
    }

    /// Clear the visible composition and finish the riti input session.
    pub fn reset(&mut self) {
        self.context.finish_input_session();
        self.suggestion = Suggestion::empty();
        self.selected_index = 0;
    }

    pub fn suggestions(&self) -> Vec<String> {
        if self.suggestion.is_lonely() {
            if self.suggestion.is_empty() {
                Vec::new()
            } else {
                vec![self.suggestion.get_lonely_suggestion().to_owned()]
            }
        } else {
            self.suggestion.get_suggestions().to_vec()
        }
    }

    pub fn preedit(&self) -> Option<String> {
        if self.suggestion.is_empty() {
            return None;
        }
        let index = if self.suggestion.is_lonely() {
            0
        } else {
            self.selected_index
        };
        Some(self.suggestion.get_pre_edit_text(index))
    }

    /// Return the auxiliary text for a full suggestion list.
    ///
    /// Lonely and empty suggestions do not have an auxiliary text bar.
    pub fn auxiliary_text(&self) -> Option<String> {
        if self.suggestion.is_empty() || self.suggestion.is_lonely() {
            None
        } else {
            Some(self.suggestion.get_auxiliary_text().to_owned())
        }
    }

    pub fn selected_index(&self) -> usize {
        self.selected_index
    }

    pub fn ongoing_input_session(&self) -> bool {
        self.context.ongoing_input_session()
    }

    #[cfg(test)]
    pub(crate) fn set_suggestion_for_test(&mut self, suggestion: Suggestion) {
        self.set_suggestion(suggestion);
    }

    fn set_suggestion(&mut self, suggestion: Suggestion) {
        self.selected_index = if suggestion.is_lonely() {
            0
        } else {
            let selected = suggestion.previously_selected_index();
            if selected < suggestion.len() {
                selected
            } else {
                0
            }
        };
        self.suggestion = suggestion;
    }

    fn move_selection(&mut self, down: bool) {
        if self.suggestion.is_lonely() {
            return;
        }
        let len = self.suggestion.len();
        if len == 0 {
            return;
        }
        self.selected_index = if down {
            (self.selected_index + 1) % len
        } else {
            (self.selected_index + len - 1) % len
        };
    }
}
