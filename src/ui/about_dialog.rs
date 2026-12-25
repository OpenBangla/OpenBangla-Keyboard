// Application about dialog.
//
// OpenBangla Keyboard
// Copyright (C) 2020-2026 Muhammad Mominul Huque and contributors
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.

use gtk::prelude::*;
use gtk::{AboutDialog, Window};

use super::UiError;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const WEBSITE_URL: &str = "https://openbangla.github.io/";
pub const CONTRIBUTORS_URL: &str =
    "https://github.com/OpenBangla/OpenBangla-Keyboard/graphs/contributors";
pub const LICENSE_URL: &str = "https://www.gnu.org/licenses/gpl-3.0.html";

/// Show version, project, authorship, website, and license information.
pub fn show(parent: &Window) -> Result<(), UiError> {
    let dialog = AboutDialog::new();
    dialog.set_transient_for(Some(parent));
    dialog.set_modal(true);
    dialog.set_program_name("OpenBangla Keyboard");
    dialog.set_version(Some(VERSION));
    dialog.set_comments(Some(
        "An OpenSource, Unicode compliant Bengali Input Method",
    ));
    dialog.set_copyright(Some("© 2015–2026 The OpenBangla Keyboard Authors"));
    dialog.set_website(Some(WEBSITE_URL));
    dialog.set_website_label(Some("Website"));
    dialog.set_authors(&[
        "Muhammad Mominul Huque",
        "The OpenBangla Keyboard contributors",
    ]);
    dialog.set_license(Some(&format!(
        "This program is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version.\n\nSee {LICENSE_URL} for details.\n\nContributors: {CONTRIBUTORS_URL}"
    )));
    dialog.set_wrap_license(true);
    dialog.show_all();
    dialog.run();
    dialog.hide();
    Ok(())
}
