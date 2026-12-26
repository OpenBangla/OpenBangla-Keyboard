// Conversion of the legacy Avro XML and version-1 JSON layout formats.
//
// OpenBangla Keyboard
// Copyright (C) 2016-2020 Muhammad Mominul Huque <mominul2082@gmail.com>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.
//
// Base64/85/91 en/decoders, still C-String, TSV, XML and JSON friendly.
// - rlyeh 2011..2016, zlib/libpng licensed.
//
// Extra licensing {
// - Base64 is based on code by René Nyffenegger (zlib/libpng licensed)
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
//
// The base91 alphabet and bit queue are derived from src/frontend/base.hpp.
// The zstd frame writer below emits valid raw blocks, so images remain readable
// by zstd without adding a native dependency.

use std::{
    collections::BTreeMap,
    fmt, fs, io,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use crate::layout::{parse_json, stringify_json, JsonValue};

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub enum ConversionError {
    Io(io::Error),
    UnsupportedLayout,
    InvalidLayout(String),
    InvalidXml(String),
}

impl fmt::Display for ConversionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "layout conversion I/O error: {error}"),
            Self::UnsupportedLayout => {
                write!(formatter, "only Avro Keyboard version 5 is supported")
            }
            Self::InvalidLayout(message) => write!(formatter, "invalid layout JSON: {message}"),
            Self::InvalidXml(message) => write!(formatter, "invalid Avro layout XML: {message}"),
        }
    }
}

impl std::error::Error for ConversionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for ConversionError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Convert an Avro Keyboard version-5 XML layout into OpenBangla JSON.
pub fn convert_avro_v5(input: &Path, output_dir: &Path) -> Result<PathBuf, ConversionError> {
    let xml = fs::read_to_string(input)?;
    let roots = parse_xml(&xml).map_err(ConversionError::InvalidXml)?;
    let mut elements = Vec::new();
    for root in &roots {
        collect_leaves(root, &mut elements);
    }

    let mut version = None;
    let mut layout_name = None;
    let mut layout_version = None;
    let mut developer_name = None;
    let mut developer_comment = None;
    let mut image0 = None;
    let mut image1 = None;
    let mut keys = BTreeMap::new();

    for element in elements {
        let name = element.name.as_str();
        let text = element.text.trim();
        match name {
            "AvroKeyboardVersion" => version = Some(text.to_owned()),
            "LayoutName" => layout_name = Some(text.to_owned()),
            "LayoutVersion" => layout_version = Some(text.to_owned()),
            "DeveloperName" => developer_name = Some(text.to_owned()),
            "DeveloperComment" => developer_comment = Some(text.to_owned()),
            "ImageNormalShift" => image0 = Some(convert_image_data(text)),
            "ImageAltGrShift" => image1 = Some(convert_image_data(text)),
            _ if is_key_element(name) => {
                keys.insert(convert_key_name(name), JsonValue::String(text.to_owned()));
            }
            _ => {}
        }
    }

    match version.as_deref() {
        Some("5") => {}
        Some(_) => return Err(ConversionError::UnsupportedLayout),
        None => {
            return Err(ConversionError::InvalidXml(
                "missing AvroKeyboardVersion".to_owned(),
            ))
        }
    }

    let mut info_layout = BTreeMap::new();
    if let Some(name) = layout_name {
        info_layout.insert("name".to_owned(), JsonValue::String(name));
    }
    if let Some(version) = layout_version {
        info_layout.insert("version".to_owned(), JsonValue::String(version));
    }
    if image0.is_some() || image1.is_some() {
        if let Some(image) = image0 {
            info_layout.insert("image0".to_owned(), JsonValue::String(image));
        }
        if let Some(image) = image1 {
            info_layout.insert("image1".to_owned(), JsonValue::String(image));
        }
    }
    let mut developer = BTreeMap::new();
    if let Some(name) = developer_name {
        developer.insert("name".to_owned(), JsonValue::String(name));
    }
    if let Some(comment) = developer_comment {
        developer.insert("comment".to_owned(), JsonValue::String(comment));
    }
    info_layout.insert("developer".to_owned(), JsonValue::Object(developer));

    let output = make_layout(info_layout, keys);
    write_layout_json(input, output_dir, &output)
}

/// Convert the version-1 JSON layout format used by old user directories.
pub fn convert_layout_format(input: &Path, output_dir: &Path) -> Result<PathBuf, ConversionError> {
    let contents = fs::read_to_string(input)?;
    let old = parse_json(&contents).map_err(ConversionError::InvalidLayout)?;
    let old_root = old
        .as_object()
        .ok_or_else(|| ConversionError::InvalidLayout("expected an object".to_owned()))?;
    let (old_info_layout, old_keys) = validate_v1_layout(old_root)?;

    let mut keys = BTreeMap::new();
    for (key, value) in old_keys {
        keys.insert(convert_key_name(key), value.clone());
    }

    let mut info_layout = BTreeMap::new();
    if let Some(developer) = old_info_layout.get("developer") {
        info_layout.insert("developer".to_owned(), developer.clone());
    } else {
        info_layout.insert("developer".to_owned(), JsonValue::Object(BTreeMap::new()));
    }
    for field in ["name", "version"] {
        if let Some(value) = old_info_layout.get(field) {
            info_layout.insert(field.to_owned(), value.clone());
        }
    }
    for (old_field, new_field) in [("image0", "image0"), ("image1", "image1")] {
        if let Some(image) = old_info_layout.get(old_field).and_then(JsonValue::as_str) {
            info_layout.insert(
                new_field.to_owned(),
                JsonValue::String(convert_image_data(image)),
            );
        }
    }

    let output = make_layout(info_layout, keys);
    write_layout_json(input, output_dir, &output)
}

fn validate_v1_layout<'a>(
    old_root: &'a BTreeMap<String, JsonValue>,
) -> Result<
    (
        &'a BTreeMap<String, JsonValue>,
        &'a BTreeMap<String, JsonValue>,
    ),
    ConversionError,
> {
    let info = old_root
        .get("info")
        .and_then(JsonValue::as_object)
        .ok_or_else(|| ConversionError::InvalidLayout("missing info object".to_owned()))?;
    let info_layout = info
        .get("layout")
        .and_then(JsonValue::as_object)
        .ok_or_else(|| ConversionError::InvalidLayout("missing info.layout object".to_owned()))?;
    let name = info_layout
        .get("name")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| ConversionError::InvalidLayout("layout name must be a string".to_owned()))?;
    if name.is_empty() {
        return Err(ConversionError::InvalidLayout(
            "layout name must not be empty".to_owned(),
        ));
    }
    info_layout
        .get("version")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| {
            ConversionError::InvalidLayout("layout version must be a string".to_owned())
        })?;

    if let Some(developer) = info_layout.get("developer") {
        let developer = developer.as_object().ok_or_else(|| {
            ConversionError::InvalidLayout("developer must be an object".to_owned())
        })?;
        for field in ["name", "comment"] {
            if let Some(value) = developer.get(field) {
                if value.as_str().is_none() {
                    return Err(ConversionError::InvalidLayout(format!(
                        "developer {field} must be a string"
                    )));
                }
            }
        }
    }
    for field in ["image0", "image1"] {
        if let Some(value) = info_layout.get(field) {
            if value.as_str().is_none() {
                return Err(ConversionError::InvalidLayout(format!(
                    "{field} must be a string"
                )));
            }
        }
    }

    let old_keys = old_root
        .get("layout")
        .and_then(JsonValue::as_object)
        .ok_or_else(|| ConversionError::InvalidLayout("missing layout key object".to_owned()))?;
    for (key, value) in old_keys {
        if value.as_str().is_none() {
            return Err(ConversionError::InvalidLayout(format!(
                "layout key {key} must have a string value"
            )));
        }
    }
    Ok((info_layout, old_keys))
}

fn make_layout(
    info_layout: BTreeMap<String, JsonValue>,
    keys: BTreeMap<String, JsonValue>,
) -> JsonValue {
    let mut info = BTreeMap::new();
    info.insert("layout".to_owned(), JsonValue::Object(info_layout));
    info.insert("type".to_owned(), JsonValue::String("fixed".to_owned()));
    info.insert("version".to_owned(), JsonValue::String("2".to_owned()));
    let mut root = BTreeMap::new();
    root.insert("info".to_owned(), JsonValue::Object(info));
    root.insert("layout".to_owned(), JsonValue::Object(keys));
    JsonValue::Object(root)
}

fn write_layout_json(
    input: &Path,
    output_dir: &Path,
    layout: &JsonValue,
) -> Result<PathBuf, ConversionError> {
    let stem = input.file_stem().ok_or_else(|| {
        ConversionError::InvalidLayout(format!("input has no file name: {}", input.display()))
    })?;
    let output = output_dir.join(stem).with_extension("json");
    // Parse and serialize before touching the destination. In particular, a
    // malformed old layout must not truncate an existing converted layout.
    let serialized = stringify_json(layout);
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    atomic_write(&output, serialized.as_bytes())?;
    Ok(output)
}

pub(crate) fn atomic_write(path: &Path, contents: &[u8]) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("layout");
    let permissions = match fs::metadata(path) {
        Ok(metadata) => Some(metadata.permissions()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };

    for _ in 0..128 {
        let id = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temporary = parent.join(format!(".{name}.{}.{id}.tmp", std::process::id()));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(mut handle) => {
                let result = (|| -> io::Result<()> {
                    if let Some(permissions) = &permissions {
                        fs::set_permissions(&temporary, permissions.clone())?;
                    }
                    handle.write_all(contents)?;
                    handle.sync_all()?;
                    drop(handle);
                    fs::rename(&temporary, path)?;
                    Ok(())
                })();
                if result.is_err() {
                    let _ = fs::remove_file(&temporary);
                }
                return result;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not allocate a temporary layout file",
    ))
}

fn is_key_element(name: &str) -> bool {
    name != "KeyData" && (name.contains("Key") || name.contains("Num"))
}

fn convert_key_name(name: &str) -> String {
    let mut key = name.to_owned();
    for (old, new) in [
        ("OEM1", "Semicolon"),
        ("OEM2", "Slash"),
        ("OEM3", "BackQuote"),
        ("OEM4", "OpenBracket"),
        ("OEM5", "BackSlash"),
        ("OEM6", "CloseBracket"),
        ("OEM7", "Quote"),
        ("MINUS", "Minus"),
        ("PLUS", "Equals"),
        ("PERIOD", "Period"),
        ("COMMA", "Comma"),
    ] {
        key = key.replace(old, new);
    }
    convert_legacy_key(&key).unwrap_or(key)
}

fn convert_legacy_key(key: &str) -> Option<String> {
    let rest = key.strip_prefix("Key_")?;
    let (base, modifier) = rest.split_once('_')?;

    if base.len() == 1 && base.as_bytes()[0].is_ascii_alphabetic() {
        let upper = base.as_bytes()[0] as char;
        let lower = upper.to_ascii_lowercase();
        return Some(match modifier {
            "Normal" | "AltGr" => format!("Key_{lower}_{modifier}"),
            "Shift" => format!("Key_{upper}_Normal"),
            "ShiftAltGr" => format!("Key_{upper}_AltGr"),
            _ => return None,
        });
    }

    if base.len() == 1 && base.as_bytes()[0].is_ascii_digit() {
        let digit = base.as_bytes()[0] as char;
        return Some(match modifier {
            "Normal" | "AltGr" => key.to_owned(),
            "Shift" => format!("Key_{}_Normal", shifted_digit(digit)?),
            "ShiftAltGr" => format!("Key_{}_AltGr", shifted_digit(digit)?),
            _ => return None,
        });
    }

    let converted = match (base, modifier) {
        ("BackQuote", "Normal" | "AltGr") => format!("Key_Grave_{modifier}"),
        ("BackQuote", "Shift") => "Key_Tilde_Normal".to_owned(),
        ("BackQuote", "ShiftAltGr") => "Key_Tilde_AltGr".to_owned(),
        ("BackSlash", "Normal" | "AltGr") => key.to_owned(),
        ("BackSlash", "Shift") => "Key_Bar_Normal".to_owned(),
        ("BackSlash", "ShiftAltGr") => "Key_Bar_AltGr".to_owned(),
        ("CloseBracket", "Normal" | "AltGr") => format!("Key_BracketRight_{modifier}"),
        ("CloseBracket", "Shift") => "Key_BraceRight_Normal".to_owned(),
        ("CloseBracket", "ShiftAltGr") => "Key_BraceRight_AltGr".to_owned(),
        ("OpenBracket", "Normal" | "AltGr") => format!("Key_BracketLeft_{modifier}"),
        ("OpenBracket", "Shift") => "Key_BraceLeft_Normal".to_owned(),
        ("OpenBracket", "ShiftAltGr") => "Key_BraceLeft_AltGr".to_owned(),
        ("Quote", "Normal" | "AltGr") => format!("Key_Apostrophe_{modifier}"),
        ("Quote", "Shift") => "Key_Quote_Normal".to_owned(),
        ("Quote", "ShiftAltGr") => "Key_Quote_AltGr".to_owned(),
        ("Comma", "Normal" | "AltGr") => key.to_owned(),
        ("Comma", "Shift") => "Key_Less_Normal".to_owned(),
        ("Comma", "ShiftAltGr") => "Key_Less_AltGr".to_owned(),
        ("Equals", "Normal" | "AltGr") => key.to_owned(),
        ("Equals", "Shift") => "Key_Plus_Normal".to_owned(),
        ("Equals", "ShiftAltGr") => "Key_Plus_AltGr".to_owned(),
        ("Minus", "Normal" | "AltGr") => key.to_owned(),
        ("Minus", "Shift") => "Key_UnderScore_Normal".to_owned(),
        ("Minus", "ShiftAltGr") => "Key_UnderScore_AltGr".to_owned(),
        ("Period", "Normal" | "AltGr") => key.to_owned(),
        ("Period", "Shift") => "Key_Greater_Normal".to_owned(),
        ("Period", "ShiftAltGr") => "Key_Greater_AltGr".to_owned(),
        ("Semicolon", "Normal" | "AltGr") => key.to_owned(),
        ("Semicolon", "Shift") => "Key_Colon_Normal".to_owned(),
        ("Semicolon", "ShiftAltGr") => "Key_Colon_AltGr".to_owned(),
        ("Slash", "Normal" | "AltGr") => key.to_owned(),
        ("Slash", "Shift") => "Key_Question_Normal".to_owned(),
        ("Slash", "ShiftAltGr") => "Key_Question_AltGr".to_owned(),
        ("BackBracket", "Normal" | "AltGr") => format!("Key_BackSlash_{modifier}"),
        ("BackBracket", "Shift") => "Key_Bar_Normal".to_owned(),
        ("BackBracket", "ShiftAltGr") => "Key_Bar_AltGr".to_owned(),
        _ => return None,
    };
    Some(converted)
}

fn shifted_digit(digit: char) -> Option<&'static str> {
    Some(match digit {
        '0' => "ParenRight",
        '1' => "Exclaim",
        '2' => "At",
        '3' => "Hash",
        '4' => "Dollar",
        '5' => "Percent",
        '6' => "Circum",
        '7' => "Ampersand",
        '8' => "Asterisk",
        '9' => "ParenLeft",
        _ => return None,
    })
}

#[derive(Debug)]
struct XmlNode {
    name: String,
    text: String,
    children: Vec<XmlNode>,
}

fn collect_leaves<'a>(node: &'a XmlNode, output: &mut Vec<&'a XmlNode>) {
    if node.children.is_empty() {
        output.push(node);
    } else {
        for child in &node.children {
            collect_leaves(child, output);
        }
    }
}

fn parse_xml(input: &str) -> Result<Vec<XmlNode>, String> {
    let mut parser = XmlParser { input, position: 0 };
    let mut roots = Vec::new();
    parser.skip_misc()?;
    while parser.position < input.len() {
        roots.push(parser.parse_node()?);
        parser.skip_misc()?;
    }
    if roots.is_empty() {
        return Err("no root element".to_owned());
    }
    if roots.len() != 1 {
        return Err("expected exactly one root element".to_owned());
    }
    if roots[0].name != "AvroKeyboard" {
        return Err(format!(
            "expected AvroKeyboard root, found {}",
            roots[0].name
        ));
    }
    Ok(roots)
}

struct XmlParser<'a> {
    input: &'a str,
    position: usize,
}

impl XmlParser<'_> {
    fn parse_node(&mut self) -> Result<XmlNode, String> {
        self.expect('<')?;
        if self.peek() == Some('/') || self.peek() == Some('!') || self.peek() == Some('?') {
            return Err(format!("unexpected markup at byte {}", self.position));
        }
        let name = self.read_name()?;
        self.skip_attributes()?;
        if self.consume_str("/>") {
            return Ok(XmlNode {
                name,
                text: String::new(),
                children: Vec::new(),
            });
        }
        self.expect('>')?;
        let mut node = XmlNode {
            name: name.clone(),
            text: String::new(),
            children: Vec::new(),
        };
        loop {
            if self.position >= self.input.len() {
                return Err(format!("unclosed element {name}"));
            }
            if self.input[self.position..].starts_with("</") {
                self.position += 2;
                let closing = self.read_name()?;
                self.skip_whitespace();
                self.expect('>')?;
                if closing != name {
                    return Err(format!("mismatched closing element {closing} for {name}"));
                }
                return Ok(node);
            }
            if self.input[self.position..].starts_with("<!--") {
                self.skip_comment()?;
                continue;
            }
            if self.input[self.position..].starts_with("<![CDATA[") {
                self.position += 9;
                let end = self.input[self.position..]
                    .find("]]>")
                    .ok_or_else(|| "unterminated CDATA section".to_owned())?;
                node.text
                    .push_str(&self.input[self.position..self.position + end]);
                self.position += end + 3;
                continue;
            }
            if self.input[self.position..].starts_with("<?") {
                self.skip_processing_instruction()?;
                continue;
            }
            if self.peek() == Some('<') {
                node.children.push(self.parse_node()?);
                continue;
            }
            let end = self.input[self.position..]
                .find('<')
                .map(|offset| self.position + offset)
                .unwrap_or(self.input.len());
            let text = decode_xml_entities(&self.input[self.position..end])?;
            node.text.push_str(&text);
            self.position = end;
        }
    }

    fn read_name(&mut self) -> Result<String, String> {
        let start = self.position;
        while let Some(character) = self.input[self.position..].chars().next() {
            if character.is_whitespace() || matches!(character, '/' | '>' | '=') {
                break;
            }
            self.position += character.len_utf8();
        }
        if self.position == start {
            Err(format!("expected an XML name at byte {start}"))
        } else {
            Ok(self.input[start..self.position].to_owned())
        }
    }

    fn skip_attributes(&mut self) -> Result<(), String> {
        loop {
            self.skip_whitespace();
            match self.peek() {
                Some('>') | Some('/') => return Ok(()),
                Some(_) => {
                    self.read_name()?;
                    self.skip_whitespace();
                    self.expect('=')?;
                    self.skip_whitespace();
                    let quote = self
                        .peek()
                        .ok_or_else(|| "missing attribute value".to_owned())?;
                    if quote != '\'' && quote != '"' {
                        return Err("XML attribute values must be quoted".to_owned());
                    }
                    self.position += 1;
                    let end = self.input[self.position..]
                        .find(quote)
                        .ok_or_else(|| "unterminated XML attribute".to_owned())?;
                    self.position += end + 1;
                }
                None => return Err("unterminated start tag".to_owned()),
            }
        }
    }

    fn skip_misc(&mut self) -> Result<(), String> {
        loop {
            self.skip_whitespace();
            if self.input[self.position..].starts_with("<?") {
                self.skip_processing_instruction()?;
            } else if self.input[self.position..].starts_with("<!--") {
                self.skip_comment()?;
            } else if self.input[self.position..].starts_with("<!") {
                // Do not expand document type declarations or external entities.
                let end = self.input[self.position..]
                    .find('>')
                    .ok_or_else(|| "unterminated XML declaration".to_owned())?;
                self.position += end + 1;
            } else {
                return Ok(());
            }
        }
    }

    fn skip_comment(&mut self) -> Result<(), String> {
        self.position += 4;
        let end = self.input[self.position..]
            .find("-->")
            .ok_or_else(|| "unterminated XML comment".to_owned())?;
        self.position += end + 3;
        Ok(())
    }

    fn skip_processing_instruction(&mut self) -> Result<(), String> {
        self.position += 2;
        let end = self.input[self.position..]
            .find("?>")
            .ok_or_else(|| "unterminated processing instruction".to_owned())?;
        self.position += end + 2;
        Ok(())
    }

    fn skip_whitespace(&mut self) {
        while let Some(character) = self.input[self.position..].chars().next() {
            if !character.is_whitespace() {
                break;
            }
            self.position += character.len_utf8();
        }
    }

    fn peek(&self) -> Option<char> {
        self.input[self.position..].chars().next()
    }

    fn expect(&mut self, expected: char) -> Result<(), String> {
        if self.peek() == Some(expected) {
            self.position += expected.len_utf8();
            Ok(())
        } else {
            Err(format!("expected {expected:?} at byte {}", self.position))
        }
    }

    fn consume_str(&mut self, value: &str) -> bool {
        if self.input[self.position..].starts_with(value) {
            self.position += value.len();
            true
        } else {
            false
        }
    }
}

fn decode_xml_entities(input: &str) -> Result<String, String> {
    let mut output = String::new();
    let mut position = 0;
    while let Some(relative) = input[position..].find('&') {
        let start = position + relative;
        output.push_str(&input[position..start]);
        let end = input[start..]
            .find(';')
            .map(|offset| start + offset)
            .ok_or_else(|| "unterminated XML entity".to_owned())?;
        let entity = &input[start + 1..end];
        let character = match entity {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "apos" => '\'',
            "quot" => '"',
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                let value = u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
                    .ok_or_else(|| format!("invalid XML entity &{entity};"))?;
                output.push(value);
                position = end + 1;
                continue;
            }
            _ if entity.starts_with('#') => {
                let value = entity[1..]
                    .parse::<u32>()
                    .ok()
                    .and_then(char::from_u32)
                    .ok_or_else(|| format!("invalid XML entity &{entity};"))?;
                output.push(value);
                position = end + 1;
                continue;
            }
            _ => return Err(format!("unknown XML entity &{entity};")),
        };
        output.push(character);
        position = end + 1;
    }
    output.push_str(&input[position..]);
    Ok(output)
}

fn convert_image_data(data: &str) -> String {
    let compact: String = data
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    let image = decode_base64(&compact);
    let frame = raw_zstd_frame(&image);
    base91_encode(&frame)
}

fn decode_base64(input: &str) -> Vec<u8> {
    let mut values = Vec::new();
    for byte in input.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        };
        values.push(value);
    }
    let mut output = Vec::new();
    for chunk in values.chunks(4) {
        if chunk.len() >= 2 {
            output.push((chunk[0] << 2) | (chunk[1] >> 4));
        }
        if chunk.len() >= 3 {
            output.push((chunk[1] << 4) | (chunk[2] >> 2));
        }
        if chunk.len() == 4 {
            output.push((chunk[2] << 6) | chunk[3]);
        }
    }
    output
}

/// Encode bytes as a zstd frame made of raw blocks. Raw blocks are a standard
/// zstd representation and avoid a runtime dependency on libzstd.
fn raw_zstd_frame(data: &[u8]) -> Vec<u8> {
    let mut frame = vec![0x28, 0xb5, 0x2f, 0xfd, 0xe0];
    frame.extend_from_slice(&(data.len() as u64).to_le_bytes());
    if data.is_empty() {
        frame.extend_from_slice(&[1, 0, 0]);
        return frame;
    }
    let chunks: Vec<&[u8]> = data.chunks(128 * 1024).collect();
    for (index, chunk) in chunks.iter().enumerate() {
        let last = index + 1 == chunks.len();
        let header = ((chunk.len() as u32) << 3) | u32::from(last);
        frame.extend_from_slice(&header.to_le_bytes()[..3]);
        frame.extend_from_slice(chunk);
    }
    frame
}

const BASE91_ALPHABET: &[u8; 91] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789!#$%&()*+,./:;-=\\?@[]^_`{|}~'";

fn base91_encode(data: &[u8]) -> String {
    let mut output = String::new();
    let mut queue = 0u64;
    let mut bits = 0u32;
    for byte in data {
        queue |= u64::from(*byte) << bits;
        bits += 8;
        if bits > 13 {
            let mut value = (queue & 8191) as usize;
            if value > 88 {
                queue >>= 13;
                bits -= 13;
            } else {
                value = (queue & 16383) as usize;
                queue >>= 14;
                bits -= 14;
            }
            output.push(BASE91_ALPHABET[value % 91] as char);
            output.push(BASE91_ALPHABET[value / 91] as char);
        }
    }
    if bits != 0 {
        output.push(BASE91_ALPHABET[(queue % 91) as usize] as char);
        if bits > 7 || queue > 90 {
            output.push(BASE91_ALPHABET[(queue / 91) as usize] as char);
        }
    }
    output
}
