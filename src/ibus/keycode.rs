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

// iBus key values and modifier masks from the X11/IBus ABI.
// The mapping is ported from src/engine/ibus/keycode.h.

use riti::{
    context::{MODIFIER_ALT_GR, MODIFIER_SHIFT},
    keycodes as vc,
};

pub const SHIFT_MASK: u32 = 1 << 0;
pub const CONTROL_MASK: u32 = 1 << 2;
pub const MOD1_MASK: u32 = 1 << 3;
pub const RELEASE_MASK: u32 = 1 << 30;

pub const KEY_BACKSPACE: u32 = 0xff08;
pub const KEY_TAB: u32 = 0xff09;
pub const KEY_RETURN: u32 = 0xff0d;
pub const KEY_LEFT: u32 = 0xff51;
pub const KEY_UP: u32 = 0xff52;
pub const KEY_RIGHT: u32 = 0xff53;
pub const KEY_DOWN: u32 = 0xff54;
pub const KEY_KP_ENTER: u32 = 0xff8d;
pub const KEY_SHIFT_L: u32 = 0xffe1;
pub const KEY_SHIFT_R: u32 = 0xffe2;
pub const KEY_CONTROL_L: u32 = 0xffe3;
pub const KEY_CONTROL_R: u32 = 0xffe4;
pub const KEY_META_L: u32 = 0xffe7;
pub const KEY_META_R: u32 = 0xffe8;
pub const KEY_ALT_L: u32 = 0xffe9;
pub const KEY_ALT_R: u32 = 0xffea;
pub const KEY_ISO_LEVEL3_SHIFT: u32 = 0xfe03;
pub const KEY_SPACE: u32 = 0x020;

/// The modifier state needed by the legacy engine and by riti.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
    /// Whether the right Alt/AltGr key is currently held.
    pub alt_gr: bool,
}

impl Modifiers {
    /// Convert to the bit flags accepted by `RitiContext`.
    pub fn rito_bits(self) -> u8 {
        let mut bits = 0;
        if self.shift {
            bits |= MODIFIER_SHIFT;
        }
        if (self.control && self.alt) || self.alt_gr {
            bits |= MODIFIER_ALT_GR;
        }
        bits
    }

    /// Ctrl-only and left-Alt-only combinations are not handled by riti.
    pub fn is_rejected(self) -> bool {
        (self.control && !self.alt) || (!self.control && self.alt && !self.alt_gr)
    }
}

pub fn map_modifiers(state: u32, alt_gr: bool) -> Modifiers {
    Modifiers {
        shift: state & SHIFT_MASK != 0,
        control: state & CONTROL_MASK != 0,
        alt: state & MOD1_MASK != 0,
        alt_gr,
    }
}

/// Map an iBus/X11 key value to the corresponding riti key code.
pub fn map_key(keyval: u32) -> Option<u16> {
    let key = match keyval {
        0x060 | 0xfe50 => vc::VC_GRAVE,
        0x07e => vc::VC_TILDE,

        0x030 => vc::VC_0,
        0x031 => vc::VC_1,
        0x032 => vc::VC_2,
        0x033 => vc::VC_3,
        0x034 => vc::VC_4,
        0x035 => vc::VC_5,
        0x036 => vc::VC_6,
        0x037 => vc::VC_7,
        0x038 => vc::VC_8,
        0x039 => vc::VC_9,

        0x029 => vc::VC_PAREN_RIGHT,
        0x021 => vc::VC_EXCLAIM,
        0x040 => vc::VC_AT,
        0x023 => vc::VC_HASH,
        0x024 => vc::VC_DOLLAR,
        0x025 => vc::VC_PERCENT,
        0x05e => vc::VC_CIRCUM,
        0x026 => vc::VC_AMPERSAND,
        0x02a => vc::VC_ASTERISK,
        0x028 => vc::VC_PAREN_LEFT,

        0x02d => vc::VC_MINUS,
        0x05f => vc::VC_UNDERSCORE,
        0x03d => vc::VC_EQUALS,
        0x02b => vc::VC_PLUS,

        0x061..=0x07a => vc::VC_A + (keyval - 0x061) as u16,
        0x041..=0x05a => vc::VC_A_SHIFT + (keyval - 0x041) as u16,

        0x05b => vc::VC_BRACKET_LEFT,
        0x07b => vc::VC_BRACE_LEFT,
        0x05d => vc::VC_BRACKET_RIGHT,
        0x07d => vc::VC_BRACE_RIGHT,
        0x05c => vc::VC_BACK_SLASH,
        0x07c => vc::VC_BAR,
        0x02f => vc::VC_SLASH,
        0x03f => vc::VC_QUESTION,
        0x03b => vc::VC_SEMICOLON,
        0x03a => vc::VC_COLON,
        0x02c => vc::VC_COMMA,
        0x03c => vc::VC_LESS,
        0x02e => vc::VC_PERIOD,
        0x03e => vc::VC_GREATER,
        0x027 => vc::VC_APOSTROPHE,
        0x022 => vc::VC_QUOTE,

        0xffaf => vc::VC_KP_DIVIDE,
        0xffaa => vc::VC_KP_MULTIPLY,
        0xffad => vc::VC_KP_SUBTRACT,
        0xffbd => vc::VC_KP_EQUALS,
        0xffab => vc::VC_KP_ADD,
        KEY_KP_ENTER => vc::VC_KP_ENTER,
        0xffae => vc::VC_KP_DECIMAL,
        0xffb1 => vc::VC_KP_1,
        0xffb2 => vc::VC_KP_2,
        0xffb3 => vc::VC_KP_3,
        0xffb4 => vc::VC_KP_4,
        0xffb5 => vc::VC_KP_5,
        0xffb6 => vc::VC_KP_6,
        0xffb7 => vc::VC_KP_7,
        0xffb8 => vc::VC_KP_8,
        0xffb9 => vc::VC_KP_9,
        0xffb0 => vc::VC_KP_0,
        _ => return None,
    };
    Some(key)
}
