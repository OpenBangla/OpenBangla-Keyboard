// User autocorrect dictionary editor.
//
// OpenBangla Keyboard
// Copyright (C) 2018-2026 Muhammad Mominul Huque and contributors
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.

use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use gtk::prelude::*;
use gtk::{
    Box, Button, ComboBoxText, Dialog, DialogFlags, Entry, Label, Orientation, ResponseType, Window,
};

use crate::{
    conversion::atomic_write,
    layout::{parse_json, stringify_json, JsonValue},
    paths::Paths,
};

use super::UiError;

/// System and user autocorrect maps. User entries replace system entries with
/// the same replacement key, as in the original frontend.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutocorrectEntries {
    pub system: BTreeMap<String, String>,
    pub user: BTreeMap<String, String>,
}

impl AutocorrectEntries {
    pub fn merged(&self) -> BTreeMap<String, String> {
        let mut merged = self.system.clone();
        merged.extend(self.user.clone());
        merged
    }
}

fn io_message(context: &str, error: std::io::Error) -> UiError {
    UiError::Message(format!("{context}: {error}"))
}

/// Read the existing flat JSON object format. A missing file is an empty map;
/// malformed or non-string entries are rejected rather than overwritten.
pub fn read_entries(path: &Path) -> Result<BTreeMap<String, String>, UiError> {
    let contents = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(error) => {
            return Err(io_message(
                &format!("could not read autocorrect file {}", path.display()),
                error,
            ))
        }
    };
    let value = parse_json(&contents).map_err(|error| {
        UiError::Message(format!(
            "invalid autocorrect JSON in {}: {error}",
            path.display()
        ))
    })?;
    let object = value.as_object().ok_or_else(|| {
        UiError::Message(format!(
            "autocorrect file {} must contain a JSON object",
            path.display()
        ))
    })?;
    let mut entries = BTreeMap::new();
    for (replace, with) in object {
        let with = with.as_str().ok_or_else(|| {
            UiError::Message(format!(
                "autocorrect entry {replace:?} in {} must have a string value",
                path.display()
            ))
        })?;
        entries.insert(replace.clone(), with.to_owned());
    }
    Ok(entries)
}

pub fn load_entries(system: &Path, user: &Path) -> Result<AutocorrectEntries, UiError> {
    Ok(AutocorrectEntries {
        system: read_entries(system)?,
        user: read_entries(user)?,
    })
}

/// Save only user entries, leaving the read-only system dictionary untouched.
pub fn save_user_entries(path: &Path, entries: &BTreeMap<String, String>) -> Result<(), UiError> {
    let object = entries
        .iter()
        .map(|(replace, with)| (replace.clone(), JsonValue::String(with.clone())))
        .collect();
    let serialized = stringify_json(&JsonValue::Object(object));
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            io_message(
                &format!(
                    "could not create autocorrect directory {}",
                    parent.display()
                ),
                error,
            )
        })?;
    }
    atomic_write(path, serialized.as_bytes()).map_err(|error| {
        io_message(
            &format!("could not save autocorrect file {}", path.display()),
            error,
        )
    })?;
    Ok(())
}

/// Add or replace one user entry. Empty keys or values are not editable.
pub fn update_entry(entries: &mut BTreeMap<String, String>, replace: &str, with: &str) -> bool {
    let replace = replace.trim();
    let with = with.trim();
    if replace.is_empty() || with.is_empty() {
        return false;
    }
    entries.insert(replace.to_owned(), with.to_owned());
    true
}

fn system_autocorrect_path() -> PathBuf {
    let data_path = Paths::system_data_dir()
        .join("data")
        .join("autocorrect.json");
    if data_path.is_file() {
        data_path
    } else {
        Paths::system_data_dir().join("autocorrect.json")
    }
}

fn merged_vec(entries: &AutocorrectEntries) -> Vec<(String, String)> {
    entries.merged().into_iter().collect()
}

fn refresh_list(combo: &ComboBoxText, entries: &AutocorrectEntries, total: &Label) {
    let merged = entries.merged();
    combo.remove_all();
    for (replace, with) in &merged {
        combo.append_text(&format!("{replace} → {with}"));
    }
    total.set_text(&format!("Total entries: {}", merged.len()));
    combo.set_active(None);
}

fn update_sensitivity(replace: &Entry, with: &Entry, button: &Button) {
    button.set_sensitive(!replace.text().trim().is_empty() && !with.text().trim().is_empty());
}

/// Show the autocorrect editor. OK saves the user map; Cancel and window close
/// leave the existing user file unchanged.
pub fn show(parent: &Window) -> Result<(), UiError> {
    let system_path = system_autocorrect_path();
    let user_path = Paths::user_data_dir()?.join("autocorrect.json");
    let entries = Rc::new(RefCell::new(load_entries(&system_path, &user_path)?));

    let dialog = Dialog::with_buttons(
        Some("Autocorrect"),
        Some(parent),
        DialogFlags::MODAL,
        &[("_Cancel", ResponseType::Cancel), ("_OK", ResponseType::Ok)],
    );
    dialog.set_default_size(640, 480);
    dialog.set_default_response(ResponseType::Ok);
    let content = dialog.content_area();
    content.set_border_width(12);
    content.set_spacing(6);

    let list = ComboBoxText::new();
    list.set_hexpand(true);
    content.pack_start(&list, false, false, 0);
    let total = Label::new(Some("Total entries: 0"));
    total.set_xalign(0.0);
    content.pack_start(&total, false, false, 0);

    let replace = Entry::new();
    replace.set_placeholder_text(Some("Replace"));
    let with = Entry::new();
    with.set_placeholder_text(Some("With"));
    let form = Box::new(Orientation::Horizontal, 6);
    form.pack_start(&Label::new(Some("Replace:")), false, false, 0);
    form.pack_start(&replace, true, true, 0);
    form.pack_start(&Label::new(Some("With:")), false, false, 0);
    form.pack_start(&with, true, true, 0);
    content.pack_start(&form, false, false, 0);

    let update = Button::with_label("Update");
    update.set_sensitive(false);
    let clear = Button::with_label("Clear");
    let buttons = Box::new(Orientation::Horizontal, 6);
    buttons.pack_start(&update, false, false, 0);
    buttons.pack_start(&clear, false, false, 0);
    content.pack_start(&buttons, false, false, 0);

    refresh_list(&list, &entries.borrow(), &total);

    {
        let entries = Rc::clone(&entries);
        let replace = replace.clone();
        let with = with.clone();
        let update = update.clone();
        list.connect_changed(move |combo| {
            let selected = combo.active().map(|index| index as usize);
            let selected_entry =
                selected.and_then(|index| merged_vec(&entries.borrow()).get(index).cloned());
            if let Some((replace_text, with_text)) = selected_entry {
                replace.set_text(&replace_text);
                with.set_text(&with_text);
            }
            update_sensitivity(&replace, &with, &update);
        });
    }
    {
        let with = with.clone();
        let update = update.clone();
        replace.connect_changed(move |replace| {
            update_sensitivity(replace, &with, &update);
        });
    }
    {
        let replace = replace.clone();
        let update = update.clone();
        with.connect_changed(move |with| {
            update_sensitivity(&replace, with, &update);
        });
    }
    {
        let replace = replace.clone();
        let with = with.clone();
        let update = update.clone();
        clear.connect_clicked(move |_| {
            replace.set_text("");
            with.set_text("");
            update.set_sensitive(false);
        });
    }
    {
        let entries = Rc::clone(&entries);
        let list = list.clone();
        let total = total.clone();
        let replace = replace.clone();
        let with = with.clone();
        let update = update.clone();
        update.clone().connect_clicked(move |_| {
            let changed = {
                let mut entries = entries.borrow_mut();
                update_entry(&mut entries.user, &replace.text(), &with.text())
            };
            if changed {
                refresh_list(&list, &entries.borrow(), &total);
                replace.set_text("");
                with.set_text("");
                update.set_sensitive(false);
            }
        });
    }

    dialog.show_all();
    let response = dialog.run();
    dialog.hide();
    if response == ResponseType::Ok {
        save_user_entries(&user_path, &entries.borrow().user)?;
    }
    Ok(())
}
