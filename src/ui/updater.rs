// Update metadata parsing and GTK update checks.
//
// OpenBangla Keyboard
// Copyright (C) 2016-2026 Muhammad Mominul Huque and contributors
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// Update metadata and version comparison are based on QSimpleUpdater.
// Copyright (c) 2014-2016 Alex Spataru <alex_spataru@outlook.com>
//
// This file is part of the QSimpleUpdater library, which is released under
// the DBAD license, you can read a copy of it below:
//
// DON'T BE A DICK PUBLIC LICENSE TERMS AND CONDITIONS FOR COPYING,
// DISTRIBUTION AND MODIFICATION:
//
// Do whatever you like with the original work, just don't be a dick.
// Being a dick includes - but is not limited to - the following instances:
//
// 1a. Outright copyright infringement - Don't just copy this and change the
//     name.
// 1b. Selling the unmodified original with no work done what-so-ever, that's
//     REALLY being a dick.
// 1c. Modifying the original work to contain hidden harmful content.
//     That would make you a PROPER dick.
//
// If you become rich through modifications, related works/services, or
// supporting the original work, share the love.
// Only a dick would make loads off this work and not buy the original works
// creator(s) a pint.
//
// Code is provided with no warranty. Using somebody else's code and bitching
// when it goes wrong makes you a DONKEY dick.
// Fix the problem yourself. A non-dick would submit the fix back.

use std::time::Duration;

use gtk::prelude::*;
use gtk::{MessageDialog, ResponseType, Window};

use crate::layout::{parse_json, JsonValue};

/// The existing update-definition URL must remain unchanged.
pub const UPDATE_URL: &str =
    "https://raw.githubusercontent.com/OpenBangla/OpenBangla-Keyboard/master/UPDATES.json";
/// Name used by the original Qt updater.
pub const DEFS_URL: &str = UPDATE_URL;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateInfo {
    pub latest_version: String,
    pub open_url: String,
    pub download_url: String,
    pub changelog: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateCheck {
    UpToDate,
    UpdateAvailable(UpdateInfo),
}

/// A user-visible result of an update check. Automatic request errors are
/// logged and suppressed; manual request errors remain visible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateNotification {
    Error(String),
    UpToDate,
    UpdateAvailable(UpdateInfo),
}

fn required_string(value: &JsonValue, key: &str) -> Result<String, String> {
    value
        .get(key)
        .and_then(JsonValue::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("update metadata is missing string field {key:?}"))
}

/// Parse the existing `updates.linux` JSON object without changing its format.
pub fn parse_update_info(input: &str) -> Result<UpdateInfo, String> {
    let root = parse_json(input).map_err(|error| format!("invalid update JSON: {error}"))?;
    let updates = root
        .get("updates")
        .and_then(JsonValue::as_object)
        .ok_or_else(|| "update JSON has no updates object".to_owned())?;
    let linux = updates
        .get("linux")
        .and_then(JsonValue::as_object)
        .ok_or_else(|| "update JSON has no linux object".to_owned())?;
    let linux = JsonValue::Object(linux.clone());
    Ok(UpdateInfo {
        latest_version: required_string(&linux, "latest-version")?,
        open_url: required_string(&linux, "open-url")?,
        download_url: required_string(&linux, "download-url")?,
        changelog: required_string(&linux, "changelog")?,
    })
}

/// Compare dotted numeric versions using the original updater's rules.
pub fn is_update_available(latest: &str, current: &str) -> bool {
    let latest: Vec<&str> = latest.split('.').collect();
    let current: Vec<&str> = current.split('.').collect();
    for index in 0..latest.len().min(current.len()) {
        let latest_part = latest[index].parse::<i64>().unwrap_or(0);
        let current_part = current[index].parse::<i64>().unwrap_or(0);
        if latest_part > current_part {
            return true;
        }
        if current_part > latest_part {
            return false;
        }
    }
    latest.len() > current.len()
}

pub fn evaluate_update(input: &str, current_version: &str) -> Result<UpdateCheck, String> {
    let info = parse_update_info(input)?;
    if is_update_available(&info.latest_version, current_version) {
        Ok(UpdateCheck::UpdateAvailable(info))
    } else {
        Ok(UpdateCheck::UpToDate)
    }
}

/// Convert a check result into the notification policy. Automatic checks may
/// suppress an up-to-date message and log request errors without showing a
/// modal dialog; manual checks always show request errors.
pub fn notification_for_result(
    result: Result<UpdateCheck, String>,
    notify_no_update: bool,
    automatic: bool,
) -> Option<UpdateNotification> {
    match result {
        Err(error) if automatic => {
            eprintln!("openbangla-gui: automatic update check failed: {error}");
            None
        }
        Err(error) => Some(UpdateNotification::Error(error)),
        Ok(UpdateCheck::UpToDate) if notify_no_update => Some(UpdateNotification::UpToDate),
        Ok(UpdateCheck::UpToDate) => None,
        Ok(UpdateCheck::UpdateAvailable(info)) => Some(UpdateNotification::UpdateAvailable(info)),
    }
}

fn fetch_update_info() -> Result<UpdateInfo, String> {
    fetch_update_info_from(UPDATE_URL)
}

/// Fetch and parse update metadata with the Rust HTTP/TLS client. The URL
/// parameter keeps the network path testable against a local HTTP server.
pub fn fetch_update_info_from(url: &str) -> Result<UpdateInfo, String> {
    let response = ureq::get(url)
        .timeout(Duration::from_secs(20))
        .call()
        .map_err(|error| format!("update request failed: {error}"))?;
    let contents = response
        .into_string()
        .map_err(|error| format!("could not read update response: {error}"))?;
    parse_update_info(&contents)
}

fn show_message(
    parent: &Window,
    message_type: gtk::MessageType,
    buttons: gtk::ButtonsType,
    message: &str,
) {
    let dialog = MessageDialog::new(
        Some(parent),
        gtk::DialogFlags::MODAL,
        message_type,
        buttons,
        message,
    );
    dialog.run();
    dialog.hide();
}

fn show_result(
    parent: &Window,
    current_version: &str,
    notify_no_update: bool,
    automatic: bool,
    result: Result<UpdateCheck, String>,
) {
    match notification_for_result(result, notify_no_update, automatic) {
        Some(UpdateNotification::Error(error)) => show_message(
            parent,
            gtk::MessageType::Error,
            gtk::ButtonsType::Close,
            &format!("Could not check for updates: {error}"),
        ),
        Some(UpdateNotification::UpToDate) => show_message(
            parent,
            gtk::MessageType::Info,
            gtk::ButtonsType::Close,
            &format!(
                "You are running the latest version of OpenBangla Keyboard ({current_version})."
            ),
        ),
        Some(UpdateNotification::UpdateAvailable(info)) => {
            let dialog = MessageDialog::new(
                Some(parent),
                gtk::DialogFlags::MODAL,
                gtk::MessageType::Question,
                gtk::ButtonsType::YesNo,
                &format!(
                    "Version {} of OpenBangla Keyboard has been released!",
                    info.latest_version
                ),
            );
            dialog.set_secondary_text(Some("Would you like to open the release page?"));
            let response = dialog.run();
            dialog.hide();
            if response == ResponseType::Yes {
                let url = if info.open_url.is_empty() {
                    &info.download_url
                } else {
                    &info.open_url
                };
                if !url.is_empty() {
                    if let Err(error) = gtk::show_uri_on_window(Some(parent), url, 0) {
                        show_message(
                            parent,
                            gtk::MessageType::Error,
                            gtk::ButtonsType::Close,
                            &format!("Could not open the release page: {error}"),
                        );
                    }
                }
            }
        }
        None => {}
    }
}

/// Check in a worker thread and deliver the result to GTK's main context.
/// This is the manual-check entry point; request errors remain visible.
pub fn check_for_updates(parent: &Window, current_version: &str, notify_no_update: bool) {
    check_for_updates_with_mode(parent, current_version, notify_no_update, false);
}

/// Run an automatic startup check. Request errors are logged rather than shown
/// as modal startup errors; update-available notifications are still shown.
pub fn check_for_updates_automatic(parent: &Window, current_version: &str) {
    check_for_updates_with_mode(parent, current_version, false, true);
}

#[allow(deprecated)]
fn check_for_updates_with_mode(
    parent: &Window,
    current_version: &str,
    notify_no_update: bool,
    automatic: bool,
) {
    let (sender, receiver) = gtk::glib::MainContext::channel(gtk::glib::Priority::default());
    let thread_version = current_version.to_owned();
    std::thread::spawn(move || {
        let result = fetch_update_info().map(|info| {
            if is_update_available(&info.latest_version, &thread_version) {
                UpdateCheck::UpdateAvailable(info)
            } else {
                UpdateCheck::UpToDate
            }
        });
        let _ = sender.send(result);
    });

    let parent = parent.clone();
    let current_version = current_version.to_owned();
    let _source = receiver.attach(None, move |result| {
        show_result(
            &parent,
            &current_version,
            notify_no_update,
            automatic,
            result,
        );
        gtk::glib::ControlFlow::Break
    });
}
