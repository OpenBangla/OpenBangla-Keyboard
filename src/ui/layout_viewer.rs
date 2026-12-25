// Read-only layout details viewer.
//
// OpenBangla Keyboard
// Copyright (C) 2016-2026 Muhammad Mominul Huque and contributors
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// Base91 decoding is based on the legacy implementation in src/frontend/base.hpp.
// - Base91 is based on code by Joachim Henke {
//     Copyright (c) 2000-2006 Joachim Henke
//     http://base91.sourceforge.net/ (v0.6.0)
//     Redistribution and use in source and binary forms, with or without
//     modification, are permitted provided that the following conditions are met:
//      - Redistributions of source code must retain the above copyright notice,
//        this list of conditions and the following disclaimer.
//      - Redistributions in binary form must reproduce the above copyright notice,
//        this list of conditions and the following disclaimer in the documentation
//        and/or other materials provided with the distribution.
//      - Neither the name of Joachim Henke nor the names of his contributors may
//        be used to endorse or promote products derived from this software without
//        specific prior written permission.
//     THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
//     AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
//     IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
//     ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
//     LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
//     CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
//     SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
//     INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
//     CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
//     ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
//     POSSIBILITY OF SUCH DAMAGE.
// } }

use std::{fmt::Write as _, fs, io::Cursor};

use gtk::prelude::*;
use gtk::{
    Box, Button, Dialog, DialogFlags, Image, Label, Notebook, Orientation, ResponseType,
    ScrolledWindow, TextBuffer, TextView, Window,
};

use crate::layout::{parse_json, stringify_json, JsonValue, LayoutDesc, LayoutType};
use crate::settings::Settings;

use super::UiError;

fn layout_type_name(layout_type: LayoutType) -> &'static str {
    match layout_type {
        LayoutType::Phonetic => "Phonetic",
        LayoutType::Fixed => "Fixed",
    }
}

fn details_text(layout: &LayoutDesc) -> String {
    let mut text = String::new();
    let _ = writeln!(text, "Name: {}", layout.name);
    let _ = writeln!(text, "Type: {}", layout_type_name(layout.layout_type));
    let _ = writeln!(text, "Layout version: {}", layout.version);
    let _ = writeln!(text, "File format version: {}", layout.file_version);
    let _ = writeln!(text, "Path: {}", layout.path.display());
    let _ = writeln!(
        text,
        "Normal image: {}",
        if layout.image0.is_empty() {
            "not provided"
        } else {
            "provided"
        }
    );
    let _ = writeln!(
        text,
        "AltGr image: {}",
        if layout.image1.is_empty() {
            "not provided"
        } else {
            "provided"
        }
    );
    if !layout.developer_name.is_empty() {
        let _ = writeln!(text, "Developer: {}", layout.developer_name);
    }
    if !layout.developer_comment.is_empty() {
        let _ = writeln!(text, "\n{}", layout.developer_comment);
    }
    text
}

fn layout_contents(layout: &LayoutDesc) -> Result<String, UiError> {
    let contents = fs::read_to_string(&layout.path)?;
    let value = parse_json(&contents)
        .map_err(|error| UiError::Message(format!("invalid layout JSON: {error}")))?;
    let layout_object = value
        .get("layout")
        .and_then(JsonValue::as_object)
        .ok_or_else(|| UiError::Message("layout JSON has no layout object".to_owned()))?;
    let mut text = String::new();
    for (key, value) in layout_object {
        let _ = writeln!(text, "{key}: {}", stringify_json(value));
    }
    Ok(text)
}

fn viewer_text(layout: &LayoutDesc) -> Result<String, UiError> {
    let mut text = details_text(layout);
    text.push_str("\nLayout contents (read-only):\n");
    text.push_str(&layout_contents(layout)?);
    Ok(text)
}

const BASE91_ALPHABET: &[u8; 91] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789!#$%&()*+,./:;-=\\?@[]^_`{|}~'";

fn decode_base91(data: &str) -> Vec<u8> {
    let mut output = Vec::new();
    let mut queue = 0u32;
    let mut bits = 0u32;
    let mut first_value = None;

    for byte in data.bytes() {
        let Some(value) = BASE91_ALPHABET
            .iter()
            .position(|candidate| *candidate == byte)
            .map(|index| index as u32)
        else {
            continue;
        };
        if let Some(first) = first_value {
            let value = first + value * 91;
            queue |= value << bits;
            bits += if (value & 8191) > 88 { 13 } else { 14 };
            while bits > 7 {
                output.push(queue as u8);
                queue >>= 8;
                bits -= 8;
            }
            first_value = None;
        } else {
            first_value = Some(value);
        }
    }

    if let Some(value) = first_value {
        output.push((queue | (value << bits)) as u8);
    }
    output
}

fn decode_image(data: &str) -> Result<Vec<u8>, UiError> {
    let compressed = decode_base91(data);
    zstd::stream::decode_all(Cursor::new(compressed))
        .map_err(|error| UiError::Message(format!("could not decompress layout image: {error}")))
}

fn decode_pixbuf(data: &str) -> Result<Option<gtk::gdk_pixbuf::Pixbuf>, UiError> {
    if data.is_empty() {
        return Ok(None);
    }
    let bytes = decode_image(data)?;
    let loader = gtk::gdk_pixbuf::PixbufLoader::new();
    loader
        .write(&bytes)
        .map_err(|error| UiError::Message(format!("could not read layout image: {error}")))?;
    loader
        .close()
        .map_err(|error| UiError::Message(format!("could not read layout image: {error}")))?;
    loader.pixbuf().map(Some).ok_or_else(|| {
        UiError::Message("layout image did not contain a decodable image".to_owned())
    })
}

/// Show the selected layout's images and read-only data, and restore its saved
/// window position when it is closed.
pub fn show(parent: &Window, layout: &LayoutDesc, settings: &mut Settings) -> Result<(), UiError> {
    let contents = viewer_text(layout)?;
    let normal_pixbuf = decode_pixbuf(&layout.image0)?;
    let altgr_pixbuf = decode_pixbuf(&layout.image1)?;
    let has_images = normal_pixbuf.is_some() || altgr_pixbuf.is_some();
    let dialog = Dialog::with_buttons(
        Some(&format!("{} :: Layout Viewer", layout.name)),
        Some(parent),
        DialogFlags::MODAL,
        &[("_Close", ResponseType::Close)],
    );
    dialog.set_default_size(760, 520);
    dialog.set_keep_above(true);

    let (x, y) = settings.layout_viewer_window_position;
    if (x, y) == (0, 0) {
        dialog.set_position(gtk::WindowPosition::Center);
    }

    let content = dialog.content_area();
    content.set_border_width(12);
    content.set_spacing(12);

    let heading = Label::new(Some(&layout.name));
    heading.set_xalign(0.0);
    content.pack_start(&heading, false, false, 0);

    let notebook = Notebook::new();
    let image_page = Box::new(Orientation::Vertical, 6);
    image_page.set_border_width(6);
    let buttons = Box::new(Orientation::Horizontal, 6);
    let normal_button = Button::with_label("Normal View");
    normal_button.set_sensitive(normal_pixbuf.is_some());
    buttons.pack_start(&normal_button, false, false, 0);
    let altgr_button = Button::with_label("AltGr View");
    altgr_button.set_sensitive(altgr_pixbuf.is_some());
    buttons.pack_start(&altgr_button, false, false, 0);
    image_page.pack_start(&buttons, false, false, 0);

    let image = Image::new();
    image.set_from_pixbuf(normal_pixbuf.as_ref().or(altgr_pixbuf.as_ref()));
    image.set_hexpand(true);
    image.set_vexpand(true);
    let image_scrolled = ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    image_scrolled.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    image_scrolled.add(&image);
    image_page.pack_start(&image_scrolled, true, true, 0);
    if !has_images {
        image_page.pack_start(&Label::new(Some("No image to display!")), false, false, 0);
    }

    if let Some(pixbuf) = normal_pixbuf {
        let image = image.clone();
        normal_button.connect_clicked(move |_| {
            image.set_from_pixbuf(Some(&pixbuf));
        });
    }
    if let Some(pixbuf) = altgr_pixbuf {
        let image = image.clone();
        altgr_button.connect_clicked(move |_| {
            image.set_from_pixbuf(Some(&pixbuf));
        });
    }
    notebook.append_page(&image_page, Some(&Label::new(Some("Layout image"))));

    let text_view = TextView::new();
    text_view.set_editable(false);
    text_view.set_cursor_visible(false);
    let buffer = TextBuffer::new(None::<&gtk::TextTagTable>);
    buffer.set_text(&contents);
    text_view.set_buffer(Some(&buffer));
    let data_scrolled = ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    data_scrolled.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    data_scrolled.add(&text_view);
    notebook.append_page(&data_scrolled, Some(&Label::new(Some("Layout data"))));
    content.pack_start(&notebook, true, true, 0);

    dialog.show_all();
    if (x, y) != (0, 0) {
        dialog.move_(x, y);
    }
    let _ = dialog.run();
    let position = dialog.position();
    dialog.hide();
    settings.layout_viewer_window_position = position;
    settings.save()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn viewer_text_contains_layout_entries() {
        let layout = LayoutDesc {
            layout_type: LayoutType::Phonetic,
            file_version: 2,
            name: "Avro Phonetic".to_owned(),
            version: "4".to_owned(),
            image0: String::new(),
            image1: String::new(),
            developer_name: String::new(),
            developer_comment: String::new(),
            path: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/avrophonetic.json"),
        };

        let text = viewer_text(&layout).unwrap();

        assert!(text.contains("Name: Avro Phonetic"));
        assert!(text.contains("consonant:"));
        assert!(text.contains("patterns:"));
    }

    #[test]
    fn decodes_legacy_layout_images() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/avrophonetic.json");
        let contents = std::fs::read_to_string(path).unwrap();
        let value = parse_json(&contents).unwrap();
        let image = value
            .get("info")
            .and_then(JsonValue::as_object)
            .and_then(|info| info.get("layout"))
            .and_then(JsonValue::as_object)
            .and_then(|layout| layout.get("image0"))
            .and_then(JsonValue::as_str)
            .unwrap();

        let decoded = decode_image(image).unwrap();

        assert_eq!(&decoded[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn decodes_all_bundled_layout_images() {
        let system = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data");
        let layouts = crate::layout::discover_layouts(
            &system,
            std::path::Path::new("/nonexistent-openbangla-user-layouts"),
        )
        .unwrap();
        let mut decoded = 0;

        for layout in layouts {
            for image in [&layout.image0, &layout.image1] {
                if !image.is_empty() {
                    assert!(
                        decode_pixbuf(image).unwrap().is_some(),
                        "could not decode {} image for {}",
                        layout.name,
                        layout.path.display()
                    );
                    decoded += 1;
                }
            }
        }

        assert!(decoded > 0);
    }
}
