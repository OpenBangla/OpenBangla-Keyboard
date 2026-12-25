// GTK settings dialog.
//
// OpenBangla Keyboard
// Copyright (C) 2016-2026 Muhammad Mominul Huque and contributors
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.

use gtk::prelude::*;
use gtk::{
    Box, CheckButton, ComboBoxText, Dialog, DialogFlags, Label, Orientation, ResponseType, Window,
};

use crate::settings::Settings;

use super::UiError;

struct SettingControls {
    enter_closes_preview: CheckButton,
    candidate_orientation: ComboBoxText,
    update_check: CheckButton,
    phonetic_suggestions: CheckButton,
    include_english: CheckButton,
    fixed_suggestions: CheckButton,
    automatic_vowel: CheckButton,
    automatic_chandra: CheckButton,
    traditional_kar: CheckButton,
    old_reph: CheckButton,
    number_pad: CheckButton,
}

impl SettingControls {
    fn new() -> Self {
        let enter_closes_preview =
            CheckButton::with_label("Enter key only closes the preview window");
        let candidate_orientation = ComboBoxText::new();
        candidate_orientation.append_text("Horizontal");
        candidate_orientation.append_text("Vertical");
        let update_check = CheckButton::with_label("Automatically check for updates");
        let phonetic_suggestions = CheckButton::with_label("Show phonetic suggestions");
        let include_english =
            CheckButton::with_label("Include English words in the suggestion list");
        let fixed_suggestions = CheckButton::with_label("Show fixed-layout suggestions");
        let automatic_vowel = CheckButton::with_label("Automatically form vowels");
        let automatic_chandra = CheckButton::with_label("Automatically position chandra bindu");
        let traditional_kar = CheckButton::with_label("Use traditional kar joining");
        let old_reph = CheckButton::with_label("Use old reph behavior");
        let number_pad = CheckButton::with_label("Use the number pad");

        Self {
            enter_closes_preview,
            candidate_orientation,
            update_check,
            phonetic_suggestions,
            include_english,
            fixed_suggestions,
            automatic_vowel,
            automatic_chandra,
            traditional_kar,
            old_reph,
            number_pad,
        }
    }

    fn load(&self, settings: &Settings) {
        self.enter_closes_preview
            .set_active(settings.enter_key_closes_prev_win);
        self.candidate_orientation
            .set_active(Some(if settings.candidate_win_horizontal {
                0
            } else {
                1
            }));
        self.update_check.set_active(settings.update_check);
        self.phonetic_suggestions
            .set_active(settings.show_cw_phonetic);
        self.include_english
            .set_active(settings.include_english_prev_win);
        self.fixed_suggestions
            .set_active(settings.show_prev_win_fixed);
        self.automatic_vowel
            .set_active(settings.auto_vowel_form_fixed);
        self.automatic_chandra
            .set_active(settings.auto_chandra_pos_fixed);
        self.traditional_kar
            .set_active(settings.traditional_kar_fixed);
        self.old_reph.set_active(settings.old_reph);
        self.number_pad.set_active(settings.number_pad_fixed);
        self.include_english
            .set_sensitive(settings.show_cw_phonetic);
    }

    fn apply(&self, settings: &mut Settings) {
        settings.enter_key_closes_prev_win = self.enter_closes_preview.is_active();
        settings.candidate_win_horizontal = self.candidate_orientation.active() != Some(1);
        settings.update_check = self.update_check.is_active();
        settings.show_cw_phonetic = self.phonetic_suggestions.is_active();
        settings.include_english_prev_win = self.include_english.is_active();
        settings.show_prev_win_fixed = self.fixed_suggestions.is_active();
        settings.auto_vowel_form_fixed = self.automatic_vowel.is_active();
        settings.auto_chandra_pos_fixed = self.automatic_chandra.is_active();
        settings.traditional_kar_fixed = self.traditional_kar.is_active();
        settings.old_reph = self.old_reph.is_active();
        settings.number_pad_fixed = self.number_pad.is_active();
    }
}

fn add_group(content: &Box, title: &str, children: &[&impl IsA<gtk::Widget>]) {
    let group = gtk::Frame::new(Some(title));
    group.set_border_width(6);
    let group_box = Box::new(Orientation::Vertical, 6);
    group_box.set_border_width(6);
    for child in children {
        group_box.pack_start(*child, false, false, 0);
    }
    group.add(&group_box);
    content.pack_start(&group, false, false, 0);
}

fn apply_response(settings: &mut Settings, response: ResponseType, updated: &Settings) -> bool {
    if response == ResponseType::Ok {
        *settings = updated.clone();
        true
    } else {
        false
    }
}

/// Show the settings dialog. Changes are saved only when the user accepts it.
pub fn show(parent: &Window, settings: &mut Settings) -> Result<(), UiError> {
    let dialog = Dialog::with_buttons(
        Some("Settings"),
        Some(parent),
        DialogFlags::MODAL,
        &[("_Cancel", ResponseType::Cancel), ("_OK", ResponseType::Ok)],
    );
    dialog.set_default_size(720, 480);
    dialog.set_default_response(ResponseType::Ok);

    let controls = SettingControls::new();
    controls.load(settings);
    let content = dialog.content_area();
    content.set_border_width(6);
    content.set_spacing(6);

    let general = Box::new(Orientation::Vertical, 6);
    general.pack_start(&controls.enter_closes_preview, false, false, 0);
    let orientation_row = Box::new(Orientation::Horizontal, 6);
    orientation_row.pack_start(
        &Label::new(Some("Preview window orientation:")),
        false,
        false,
        0,
    );
    orientation_row.pack_start(&controls.candidate_orientation, false, false, 0);
    general.pack_start(&orientation_row, false, false, 0);
    general.pack_start(&controls.update_check, false, false, 0);

    let phonetic = Box::new(Orientation::Vertical, 6);
    phonetic.pack_start(&controls.phonetic_suggestions, false, false, 0);
    phonetic.pack_start(&controls.include_english, false, false, 0);

    let fixed = Box::new(Orientation::Vertical, 6);
    fixed.pack_start(&controls.fixed_suggestions, false, false, 0);
    fixed.pack_start(&controls.automatic_vowel, false, false, 0);
    fixed.pack_start(&controls.automatic_chandra, false, false, 0);
    fixed.pack_start(&controls.traditional_kar, false, false, 0);
    fixed.pack_start(&controls.old_reph, false, false, 0);
    fixed.pack_start(&controls.number_pad, false, false, 0);

    add_group(&content, "General", &[&general]);
    add_group(&content, "Phonetic keyboard layout", &[&phonetic]);
    add_group(&content, "Fixed keyboard layout", &[&fixed]);

    let english_control = controls.include_english.clone();
    controls
        .phonetic_suggestions
        .connect_toggled(move |button| {
            english_control.set_sensitive(button.is_active());
        });

    dialog.show_all();
    let response = dialog.run();
    dialog.hide();
    let mut updated = settings.clone();
    controls.apply(&mut updated);
    if apply_response(settings, response, &updated) {
        settings.save()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ok_applies_changes_and_cancel_preserves_settings() {
        let original = Settings::default();
        let mut updated = original.clone();
        updated.update_check = false;
        updated.candidate_win_horizontal = false;

        let mut accepted = original.clone();
        assert!(apply_response(&mut accepted, ResponseType::Ok, &updated));
        assert_eq!(accepted, updated);

        let mut cancelled = original.clone();
        assert!(!apply_response(
            &mut cancelled,
            ResponseType::Cancel,
            &updated
        ));
        assert_eq!(cancelled, original);
    }
}
