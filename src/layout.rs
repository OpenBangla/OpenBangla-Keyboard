use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

/// The kind of input method described by a layout file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutType {
    Phonetic,
    Fixed,
}

/// Metadata and location for one discovered keyboard layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutDesc {
    pub layout_type: LayoutType,
    pub file_version: i64,
    pub name: String,
    pub version: String,
    pub image0: String,
    pub image1: String,
    pub developer_name: String,
    pub developer_comment: String,
    pub path: PathBuf,
}

/// Find layouts in the system and per-user layout directories.
///
/// A user layout with the same display name replaces the system layout. Files
/// which are not valid OpenBangla layout JSON are ignored; this is important
/// because the data directory also contains dictionary and autocorrect files.
pub fn discover_layouts(system: &Path, user: &Path) -> io::Result<Vec<LayoutDesc>> {
    let mut layouts = Vec::new();
    discover_in_data_dir(system, &mut layouts)?;
    discover_in_data_dir(user, &mut layouts)?;
    Ok(layouts)
}

fn discover_in_data_dir(directory: &Path, layouts: &mut Vec<LayoutDesc>) -> io::Result<()> {
    // Accept both Paths::system_data_dir()/user_data_dir() and the legacy
    // layout-directory paths directly.
    discover_in_dir(directory, layouts)?;
    discover_in_dir(&directory.join("layouts"), layouts)
}

fn discover_in_dir(directory: &Path, layouts: &mut Vec<LayoutDesc>) -> io::Result<()> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|value| value.to_str()) == Some("json") {
            paths.push(path);
        }
    }
    paths.sort();

    for path in paths {
        if let Some(layout) = read_layout(&path)? {
            upsert_layout(layouts, layout);
        }
    }
    Ok(())
}

fn upsert_layout(layouts: &mut Vec<LayoutDesc>, layout: LayoutDesc) {
    if let Some(existing) = layouts
        .iter_mut()
        .find(|existing| existing.name == layout.name)
    {
        *existing = layout;
    } else {
        layouts.push(layout);
    }
}

fn read_layout(path: &Path) -> io::Result<Option<LayoutDesc>> {
    let bytes = fs::read(path)?;
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(_) => return Ok(None),
    };
    let value = match parse_json(&text) {
        Ok(value) => value,
        Err(_) => return Ok(None),
    };
    Ok(layout_desc(&value, path))
}

fn layout_desc(value: &JsonValue, path: &Path) -> Option<LayoutDesc> {
    let info = value.get("info")?.as_object()?;
    let layout = info.get("layout")?.as_object()?;
    let name = layout.get("name")?.as_str()?.to_owned();
    if name.is_empty() {
        return None;
    }
    let layout_type = match info.get("type").and_then(JsonValue::as_str) {
        Some("phonetic") => LayoutType::Phonetic,
        _ => LayoutType::Fixed,
    };
    let file_version = info.get("version").and_then(JsonValue::as_i64).unwrap_or(0);
    let version = layout
        .get("version")
        .map(json_scalar_string)
        .unwrap_or_default();
    let developer = layout.get("developer").and_then(JsonValue::as_object);
    let developer_name = developer
        .and_then(|developer| developer.get("name"))
        .and_then(JsonValue::as_str)
        .unwrap_or_default()
        .to_owned();
    let developer_comment = developer
        .and_then(|developer| developer.get("comment"))
        .and_then(JsonValue::as_str)
        .unwrap_or_default()
        .to_owned();
    let image0 = layout
        .get("image0")
        .and_then(JsonValue::as_str)
        .unwrap_or_default()
        .to_owned();
    let image1 = layout
        .get("image1")
        .and_then(JsonValue::as_str)
        .unwrap_or_default()
        .to_owned();

    Some(LayoutDesc {
        layout_type,
        file_version,
        name,
        version,
        image0,
        image1,
        developer_name,
        developer_comment,
        path: path.to_path_buf(),
    })
}

fn json_scalar_string(value: &JsonValue) -> String {
    match value {
        JsonValue::String(value) => value.clone(),
        JsonValue::Number(value) => value.clone(),
        JsonValue::Bool(value) => value.to_string(),
        _ => String::new(),
    }
}

/// A small JSON value representation used by the layout and conversion code.
/// Keeping this parser internal avoids changing the package's dependency set.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum JsonValue {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

impl JsonValue {
    pub(crate) fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            Self::Object(values) => values.get(key),
            _ => None,
        }
    }

    pub(crate) fn as_object(&self) -> Option<&BTreeMap<String, JsonValue>> {
        match self {
            Self::Object(values) => Some(values),
            _ => None,
        }
    }

    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }

    pub(crate) fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Number(value) => value.parse().ok(),
            Self::String(value) => value.parse().ok(),
            _ => None,
        }
    }
}

pub(crate) fn parse_json(input: &str) -> Result<JsonValue, String> {
    let mut parser = JsonParser { input, position: 0 };
    parser.skip_whitespace();
    let value = parser.parse_value()?;
    parser.skip_whitespace();
    if parser.position != input.len() {
        return Err(format!("unexpected data at byte {}", parser.position));
    }
    Ok(value)
}

pub(crate) fn stringify_json(value: &JsonValue) -> String {
    let mut output = String::new();
    write_json(value, &mut output);
    output
}

fn write_json(value: &JsonValue, output: &mut String) {
    match value {
        JsonValue::Null => output.push_str("null"),
        JsonValue::Bool(value) => output.push_str(if *value { "true" } else { "false" }),
        JsonValue::Number(value) => output.push_str(value),
        JsonValue::String(value) => write_json_string(value, output),
        JsonValue::Array(values) => {
            output.push('[');
            for (index, value) in values.iter().enumerate() {
                if index != 0 {
                    output.push_str(", ");
                }
                write_json(value, output);
            }
            output.push(']');
        }
        JsonValue::Object(values) => {
            output.push('{');
            for (index, (key, value)) in values.iter().enumerate() {
                if index != 0 {
                    output.push_str(", ");
                }
                write_json_string(key, output);
                output.push_str(": ");
                write_json(value, output);
            }
            output.push('}');
        }
    }
}

fn write_json_string(value: &str, output: &mut String) {
    output.push('"');
    for character in value.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\u{08}' => output.push_str("\\b"),
            '\u{0c}' => output.push_str("\\f"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            character if character <= '\u{1f}' => {
                output.push_str(&format!("\\u{:04x}", character as u32));
            }
            character => output.push(character),
        }
    }
    output.push('"');
}

struct JsonParser<'a> {
    input: &'a str,
    position: usize,
}

impl JsonParser<'_> {
    fn skip_whitespace(&mut self) {
        // JSON defines whitespace as exactly space, tab, CR, and LF. Using
        // char::is_whitespace here would also accept form feed, vertical tab,
        // and non-breaking space, which are not valid JSON whitespace.
        while matches!(
            self.input.as_bytes().get(self.position),
            Some(b' ' | b'\t' | b'\r' | b'\n')
        ) {
            self.position += 1;
        }
    }

    fn parse_value(&mut self) -> Result<JsonValue, String> {
        self.skip_whitespace();
        match self.input[self.position..].chars().next() {
            Some('{') => self.parse_object(),
            Some('[') => self.parse_array(),
            Some('"') => self.parse_string().map(JsonValue::String),
            Some('t') => self.parse_literal("true", JsonValue::Bool(true)),
            Some('f') => self.parse_literal("false", JsonValue::Bool(false)),
            Some('n') => self.parse_literal("null", JsonValue::Null),
            Some('-' | '0'..='9') => self.parse_number().map(JsonValue::Number),
            Some(character) => Err(format!(
                "unexpected character {character:?} at byte {}",
                self.position
            )),
            None => Err("expected a JSON value".to_owned()),
        }
    }

    fn parse_literal(&mut self, literal: &str, value: JsonValue) -> Result<JsonValue, String> {
        if self.input[self.position..].starts_with(literal) {
            self.position += literal.len();
            Ok(value)
        } else {
            Err(format!("invalid literal at byte {}", self.position))
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue, String> {
        self.position += 1;
        let mut values = BTreeMap::new();
        self.skip_whitespace();
        if self.consume(b'}') {
            return Ok(JsonValue::Object(values));
        }
        loop {
            self.skip_whitespace();
            if !self.consume(b'"') {
                return Err(format!("expected an object key at byte {}", self.position));
            }
            self.position -= 1;
            let key = self.parse_string()?;
            self.skip_whitespace();
            if !self.consume(b':') {
                return Err(format!("expected ':' at byte {}", self.position));
            }
            let value = self.parse_value()?;
            values.insert(key, value);
            self.skip_whitespace();
            if self.consume(b'}') {
                break;
            }
            if !self.consume(b',') {
                return Err(format!("expected ',' at byte {}", self.position));
            }
        }
        Ok(JsonValue::Object(values))
    }

    fn parse_array(&mut self) -> Result<JsonValue, String> {
        self.position += 1;
        let mut values = Vec::new();
        self.skip_whitespace();
        if self.consume(b']') {
            return Ok(JsonValue::Array(values));
        }
        loop {
            values.push(self.parse_value()?);
            self.skip_whitespace();
            if self.consume(b']') {
                break;
            }
            if !self.consume(b',') {
                return Err(format!("expected ',' at byte {}", self.position));
            }
        }
        Ok(JsonValue::Array(values))
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if !self.consume(b'"') {
            return Err(format!("expected a string at byte {}", self.position));
        }
        let mut output = String::new();
        while self.position < self.input.len() {
            let character = self.input[self.position..]
                .chars()
                .next()
                .expect("position is in bounds");
            match character {
                '"' => {
                    self.position += 1;
                    return Ok(output);
                }
                '\\' => {
                    self.position += 1;
                    let escaped = self.input[self.position..]
                        .chars()
                        .next()
                        .ok_or_else(|| "unterminated escape".to_owned())?;
                    self.position += escaped.len_utf8();
                    match escaped {
                        '"' => output.push('"'),
                        '\\' => output.push('\\'),
                        '/' => output.push('/'),
                        'b' => output.push('\u{08}'),
                        'f' => output.push('\u{0c}'),
                        'n' => output.push('\n'),
                        'r' => output.push('\r'),
                        't' => output.push('\t'),
                        'u' => output.push(self.parse_unicode_escape()?),
                        _ => return Err(format!("invalid escape at byte {}", self.position)),
                    }
                }
                character if character <= '\u{1f}' => {
                    return Err(format!(
                        "control character in string at byte {}",
                        self.position
                    ));
                }
                character => {
                    output.push(character);
                    self.position += character.len_utf8();
                }
            }
        }
        Err("unterminated string".to_owned())
    }

    fn parse_unicode_escape(&mut self) -> Result<char, String> {
        let first = self.parse_hex_quad()?;
        let scalar = if (0xd800..=0xdbff).contains(&first) {
            if !self.input[self.position..].starts_with("\\u") {
                return Err("high surrogate without a low surrogate".to_owned());
            }
            self.position += 2;
            let second = self.parse_hex_quad()?;
            if !(0xdc00..=0xdfff).contains(&second) {
                return Err("invalid low surrogate".to_owned());
            }
            0x10000 + (((u32::from(first) - 0xd800) << 10) | (u32::from(second) - 0xdc00))
        } else if (0xdc00..=0xdfff).contains(&first) {
            return Err("low surrogate without a high surrogate".to_owned());
        } else {
            u32::from(first)
        };
        char::from_u32(scalar).ok_or_else(|| "invalid Unicode escape".to_owned())
    }

    fn parse_hex_quad(&mut self) -> Result<u16, String> {
        if self.position + 4 > self.input.len() {
            return Err("short Unicode escape".to_owned());
        }
        let digits = &self.input.as_bytes()[self.position..self.position + 4];
        let mut value = 0u16;
        for digit in digits {
            value = (value << 4)
                | u16::from(match digit {
                    b'0'..=b'9' => digit - b'0',
                    b'a'..=b'f' => digit - b'a' + 10,
                    b'A'..=b'F' => digit - b'A' + 10,
                    _ => return Err("invalid Unicode escape".to_owned()),
                });
        }
        self.position += 4;
        Ok(value)
    }

    fn parse_number(&mut self) -> Result<String, String> {
        let start = self.position;
        self.consume(b'-');
        match self.input.as_bytes().get(self.position) {
            Some(b'0') => {
                self.position += 1;
                if self
                    .input
                    .as_bytes()
                    .get(self.position)
                    .is_some_and(u8::is_ascii_digit)
                {
                    return Err("leading zero in number".to_owned());
                }
            }
            Some(b'1'..=b'9') => {
                self.position += 1;
                while self
                    .input
                    .as_bytes()
                    .get(self.position)
                    .is_some_and(u8::is_ascii_digit)
                {
                    self.position += 1;
                }
            }
            _ => return Err(format!("invalid number at byte {start}")),
        }
        if self.consume(b'.') {
            let fraction_start = self.position;
            while self
                .input
                .as_bytes()
                .get(self.position)
                .is_some_and(u8::is_ascii_digit)
            {
                self.position += 1;
            }
            if self.position == fraction_start {
                return Err("missing digits after decimal point".to_owned());
            }
        }
        if self
            .input
            .as_bytes()
            .get(self.position)
            .is_some_and(|byte| matches!(byte, b'e' | b'E'))
        {
            self.position += 1;
            if self
                .input
                .as_bytes()
                .get(self.position)
                .is_some_and(|byte| matches!(byte, b'+' | b'-'))
            {
                self.position += 1;
            }
            let exponent_start = self.position;
            while self
                .input
                .as_bytes()
                .get(self.position)
                .is_some_and(u8::is_ascii_digit)
            {
                self.position += 1;
            }
            if self.position == exponent_start {
                return Err("missing exponent digits".to_owned());
            }
        }
        Ok(self.input[start..self.position].to_owned())
    }

    fn consume(&mut self, byte: u8) -> bool {
        if self.input.as_bytes().get(self.position) == Some(&byte) {
            self.position += 1;
            true
        } else {
            false
        }
    }
}
