// Avro Keyboard layout import.
//
// OpenBangla Keyboard
// Copyright (C) 2016-2026 Muhammad Mominul Huque and contributors
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.

use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{FileChooserAction, FileChooserDialog, FileFilter, ResponseType, Window};

use crate::{conversion::convert_avro_v5, paths::Paths};

use super::UiError;

/// Convert an Avro Keyboard version-5 file into the per-user layout directory.
/// Conversion is delegated to Task 2 so malformed input cannot overwrite an
/// existing layout.
pub fn import_avro_layout(input: &Path, user_data_dir: &Path) -> Result<PathBuf, UiError> {
    convert_avro_v5(input, &user_data_dir.join("layouts"))
        .map_err(|error| UiError::Message(error.to_string()))
}

/// Ask for an Avro layout, import it, and return the installed JSON path.
/// Cancelling the file chooser returns `Ok(None)`.
pub fn show(parent: &Window) -> Result<Option<PathBuf>, UiError> {
    let dialog = FileChooserDialog::with_buttons(
        Some("Select Keyboard Layout"),
        Some(parent),
        FileChooserAction::Open,
        &[
            ("_Cancel", ResponseType::Cancel),
            ("_Open", ResponseType::Accept),
        ],
    );
    let filter = FileFilter::new();
    filter.set_name(Some("Avro Keyboard 5 Keyboard Layout (*.avrolayout)"));
    filter.add_pattern("*.avrolayout");
    dialog.add_filter(filter);

    dialog.show_all();
    let response = dialog.run();
    let file = dialog.file();
    dialog.hide();
    if response != ResponseType::Accept {
        return Ok(None);
    }

    let file =
        file.ok_or_else(|| UiError::Message("No keyboard layout file was selected.".to_owned()))?;
    let input = file
        .path()
        .ok_or_else(|| UiError::Message("The selected layout path is not available.".to_owned()))?;
    if input.extension().and_then(|value| value.to_str()) != Some("avrolayout") {
        return Err(UiError::Message(
            "OpenBangla Keyboard only supports Avro Keyboard 5 .avrolayout files.".to_owned(),
        ));
    }

    let output = import_avro_layout(&input, &Paths::user_data_dir()?)?;
    let message = gtk::MessageDialog::new(
        Some(parent),
        gtk::DialogFlags::MODAL,
        gtk::MessageType::Info,
        gtk::ButtonsType::Close,
        "Layout Installed Successfully",
    );
    message.run();
    message.hide();
    Ok(Some(output))
}
