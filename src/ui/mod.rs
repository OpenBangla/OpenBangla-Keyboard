// GTK 3 settings and layout frontend.
//
// OpenBangla Keyboard
// Copyright (C) 2016-2026 Muhammad Mominul Huque and contributors
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.

pub mod about_dialog;
pub mod autocorrect_dialog;
pub mod layout_import;
pub mod layout_viewer;
pub mod settings_dialog;
pub mod single_instance;
pub mod top_bar;
pub mod updater;

use std::{fmt, io};

use gtk::glib;

use crate::settings::SettingsError;

/// An error that prevented the GTK frontend from starting or completing an
/// operation that must be reported to the user.
#[derive(Debug)]
pub enum UiError {
    Gtk(glib::BoolError),
    Io(io::Error),
    Settings(SettingsError),
    Message(String),
}

impl fmt::Display for UiError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gtk(error) => write!(formatter, "could not initialize GTK: {error}"),
            Self::Io(error) => write!(formatter, "could not read keyboard layouts: {error}"),
            Self::Settings(error) => write!(formatter, "could not save settings: {error}"),
            Self::Message(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for UiError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Gtk(error) => Some(error),
            Self::Io(error) => Some(error),
            Self::Settings(error) => Some(error),
            Self::Message(_) => None,
        }
    }
}

impl From<glib::BoolError> for UiError {
    fn from(error: glib::BoolError) -> Self {
        Self::Gtk(error)
    }
}

impl From<io::Error> for UiError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<SettingsError> for UiError {
    fn from(error: SettingsError) -> Self {
        Self::Settings(error)
    }
}

/// Start the GTK settings and layout frontend and run its main loop.
pub fn run_gui() -> Result<(), UiError> {
    top_bar::run()
}
