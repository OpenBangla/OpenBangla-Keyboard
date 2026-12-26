use std::{
    collections::BTreeMap,
    env, fmt, fs, io,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use crate::paths::Paths;

const KNOWN_KEYS: &[&str] = &[
    "layout/name",
    "layout/path",
    "window/positions/TopBar",
    "window/positions/LayoutViewer",
    "settings/EnterKeyClosesPrevWin",
    "settings/FixedLayout/ShowPrevWin",
    "settings/FixedLayout/AutoVowelForm",
    "settings/FixedLayout/AutoChandraPos",
    "settings/FixedLayout/TraditionalKar",
    "settings/FixedLayout/NumberPad",
    "settings/FixedLayout/OldReph",
    "settings/CandidateWin/Horizontal",
    "settings/CandidateWin/Phonetic",
    "settings/UpdateCheck",
    "settings/PreviewWin/IncludeEnglishPhonetic",
    "settings/PreviousUserDataRemains",
];

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// An error encountered while reading or writing the settings file.
#[derive(Debug)]
pub enum SettingsError {
    Io(io::Error),
    InvalidPath(PathBuf),
}

impl fmt::Display for SettingsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "could not save settings: {error}"),
            Self::InvalidPath(path) => write!(
                formatter,
                "settings path is not valid UTF-8: {}",
                path.display()
            ),
        }
    }
}

impl std::error::Error for SettingsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::InvalidPath(_) => None,
        }
    }
}

impl From<io::Error> for SettingsError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// An error encountered while translating settings to the current riti API.
#[derive(Debug)]
pub enum ConfigError {
    Io(io::Error),
    InvalidLayout(String),
    InvalidDatabaseDir(PathBuf),
    InvalidUserDir(PathBuf),
    NonUtf8Path(PathBuf),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "could not prepare user data: {error}"),
            Self::InvalidLayout(layout) => {
                write!(formatter, "riti rejected the layout: {layout}")
            }
            Self::InvalidDatabaseDir(path) => write!(
                formatter,
                "riti rejected the database directory: {}",
                path.display()
            ),
            Self::InvalidUserDir(path) => write!(
                formatter,
                "riti rejected the user data directory: {}",
                path.display()
            ),
            Self::NonUtf8Path(path) => {
                write!(formatter, "path is not valid UTF-8: {}", path.display())
            }
        }
    }
}

impl std::error::Error for ConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for ConfigError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Settings stored by the original QSettings-based application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub layout_name: String,
    pub layout_path: PathBuf,
    pub top_bar_window_position: (i32, i32),
    pub layout_viewer_window_position: (i32, i32),
    pub enter_key_closes_prev_win: bool,
    pub show_prev_win_fixed: bool,
    pub auto_vowel_form_fixed: bool,
    pub auto_chandra_pos_fixed: bool,
    pub traditional_kar_fixed: bool,
    pub number_pad_fixed: bool,
    pub old_reph: bool,
    pub candidate_win_horizontal: bool,
    pub show_cw_phonetic: bool,
    pub update_check: bool,
    pub include_english_prev_win: bool,
    pub previous_user_data_remains: bool,
    // Unknown values stay encoded so QString lists and other Qt variants are
    // not changed when a known setting is saved.
    #[doc(hidden)]
    pub unknown_entries: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            layout_name: "Avro Phonetic".to_owned(),
            layout_path: Paths::system_data_dir()
                .join("layouts")
                .join("avrophonetic.json"),
            top_bar_window_position: (0, 0),
            layout_viewer_window_position: (0, 0),
            enter_key_closes_prev_win: false,
            show_prev_win_fixed: true,
            auto_vowel_form_fixed: true,
            auto_chandra_pos_fixed: true,
            traditional_kar_fixed: false,
            number_pad_fixed: true,
            old_reph: true,
            candidate_win_horizontal: true,
            show_cw_phonetic: true,
            update_check: true,
            include_english_prev_win: true,
            previous_user_data_remains: true,
            unknown_entries: BTreeMap::new(),
        }
    }
}

impl Settings {
    /// Load settings from the same per-user QSettings file as the C++ app.
    /// Missing or unreadable values retain the legacy defaults.
    pub fn load() -> Settings {
        let parsed = read_qsettings_values();
        let values = parsed.values;
        let mut settings = Self::default();

        if let Some(value) = values.get("layout/name") {
            settings.layout_name = value.clone();
        }
        if let Some(value) = values.get("layout/path") {
            settings.layout_path = PathBuf::from(value);
        }
        if let Some(value) = values
            .get("window/positions/TopBar")
            .and_then(|value| parse_point(value))
        {
            settings.top_bar_window_position = value;
        }
        if let Some(value) = values
            .get("window/positions/LayoutViewer")
            .and_then(|value| parse_point(value))
        {
            settings.layout_viewer_window_position = value;
        }

        settings.enter_key_closes_prev_win = bool_value(
            &values,
            "settings/EnterKeyClosesPrevWin",
            settings.enter_key_closes_prev_win,
        );
        settings.show_prev_win_fixed = bool_value(
            &values,
            "settings/FixedLayout/ShowPrevWin",
            settings.show_prev_win_fixed,
        );
        settings.auto_vowel_form_fixed = bool_value(
            &values,
            "settings/FixedLayout/AutoVowelForm",
            settings.auto_vowel_form_fixed,
        );
        settings.auto_chandra_pos_fixed = bool_value(
            &values,
            "settings/FixedLayout/AutoChandraPos",
            settings.auto_chandra_pos_fixed,
        );
        settings.traditional_kar_fixed = bool_value(
            &values,
            "settings/FixedLayout/TraditionalKar",
            settings.traditional_kar_fixed,
        );
        settings.number_pad_fixed = bool_value(
            &values,
            "settings/FixedLayout/NumberPad",
            settings.number_pad_fixed,
        );
        settings.old_reph = bool_value(&values, "settings/FixedLayout/OldReph", settings.old_reph);
        settings.candidate_win_horizontal = bool_value(
            &values,
            "settings/CandidateWin/Horizontal",
            settings.candidate_win_horizontal,
        );
        settings.show_cw_phonetic = bool_value(
            &values,
            "settings/CandidateWin/Phonetic",
            settings.show_cw_phonetic,
        );
        settings.update_check = bool_value(&values, "settings/UpdateCheck", settings.update_check);
        settings.include_english_prev_win = bool_value(
            &values,
            "settings/PreviewWin/IncludeEnglishPhonetic",
            settings.include_english_prev_win,
        );
        settings.previous_user_data_remains = bool_value(
            &values,
            "settings/PreviousUserDataRemains",
            settings.previous_user_data_remains,
        );
        settings.unknown_entries = parsed.unknown_entries;

        settings
    }

    /// Save all legacy keys in QSettings' native INI-style format.
    /// Comments and formatting are regenerated rather than preserved.
    pub fn save(&self) -> Result<(), SettingsError> {
        let layout_path = self
            .layout_path
            .to_str()
            .ok_or_else(|| SettingsError::InvalidPath(self.layout_path.clone()))?;
        let mut entries = self.unknown_entries.clone();
        entries.insert(
            "layout/name".to_owned(),
            encode_qt_variant_string(&self.layout_name),
        );
        entries.insert(
            "layout/path".to_owned(),
            encode_qt_variant_string(layout_path),
        );
        entries.insert(
            "window/positions/TopBar".to_owned(),
            point_string(self.top_bar_window_position),
        );
        entries.insert(
            "window/positions/LayoutViewer".to_owned(),
            point_string(self.layout_viewer_window_position),
        );
        entries.insert(
            "settings/EnterKeyClosesPrevWin".to_owned(),
            bool_string(self.enter_key_closes_prev_win),
        );
        entries.insert(
            "settings/FixedLayout/ShowPrevWin".to_owned(),
            bool_string(self.show_prev_win_fixed),
        );
        entries.insert(
            "settings/FixedLayout/AutoVowelForm".to_owned(),
            bool_string(self.auto_vowel_form_fixed),
        );
        entries.insert(
            "settings/FixedLayout/AutoChandraPos".to_owned(),
            bool_string(self.auto_chandra_pos_fixed),
        );
        entries.insert(
            "settings/FixedLayout/TraditionalKar".to_owned(),
            bool_string(self.traditional_kar_fixed),
        );
        entries.insert(
            "settings/FixedLayout/NumberPad".to_owned(),
            bool_string(self.number_pad_fixed),
        );
        entries.insert(
            "settings/FixedLayout/OldReph".to_owned(),
            bool_string(self.old_reph),
        );
        entries.insert(
            "settings/CandidateWin/Horizontal".to_owned(),
            bool_string(self.candidate_win_horizontal),
        );
        entries.insert(
            "settings/CandidateWin/Phonetic".to_owned(),
            bool_string(self.show_cw_phonetic),
        );
        entries.insert(
            "settings/UpdateCheck".to_owned(),
            bool_string(self.update_check),
        );
        entries.insert(
            "settings/PreviewWin/IncludeEnglishPhonetic".to_owned(),
            bool_string(self.include_english_prev_win),
        );
        entries.insert(
            "settings/PreviousUserDataRemains".to_owned(),
            bool_string(self.previous_user_data_remains),
        );

        let output = write_entries(&entries);
        let file = settings_file()?;
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        atomic_write(&file, &output)?;
        Ok(())
    }

    /// Translate the saved options to the Rust API exposed by current riti.
    pub fn to_riti_config(&self) -> Result<riti::config::Config, ConfigError> {
        Paths::ensure_user_dirs()?;
        let mut config = riti::config::Config::default();

        // Use riti's built-in name only for the bundled Avro layout. A user
        // layout may have the same display name but a different saved path.
        let bundled_avro_path = Paths::system_data_dir()
            .join("layouts")
            .join("avrophonetic.json");
        let layout = if self.layout_name == "Avro Phonetic" && self.layout_path == bundled_avro_path
        {
            "avro_phonetic".to_owned()
        } else {
            self.layout_path
                .to_str()
                .ok_or_else(|| ConfigError::NonUtf8Path(self.layout_path.clone()))?
                .to_owned()
        };
        if !config.set_layout_file_path(&layout) {
            return Err(ConfigError::InvalidLayout(layout));
        }

        // riti embeds its data files, but use the installed database when it
        // is available so existing installations retain their data location.
        let database_dir = Paths::system_data_dir().join("data");
        if database_dir.exists() {
            let database = database_dir
                .to_str()
                .ok_or_else(|| ConfigError::NonUtf8Path(database_dir.clone()))?;
            if !config.set_database_dir(database) {
                return Err(ConfigError::InvalidDatabaseDir(database_dir));
            }
        }

        let user_dir = Paths::user_data_dir()?;
        let user = user_dir
            .to_str()
            .ok_or_else(|| ConfigError::NonUtf8Path(user_dir.clone()))?;
        if !config.set_user_dir(user) {
            return Err(ConfigError::InvalidUserDir(user_dir));
        }

        config.set_suggestion_include_english(self.include_english_prev_win);
        config.set_phonetic_suggestion(self.show_cw_phonetic);
        config.set_fixed_suggestion(self.show_prev_win_fixed);
        config.set_fixed_automatic_vowel(self.auto_vowel_form_fixed);
        config.set_fixed_automatic_chandra(self.auto_chandra_pos_fixed);
        config.set_fixed_traditional_kar(self.traditional_kar_fixed);
        config.set_fixed_numpad(self.number_pad_fixed);
        config.set_fixed_old_reph(self.old_reph);

        Ok(config)
    }
}

#[derive(Default)]
struct ParsedSettings {
    values: BTreeMap<String, String>,
    unknown_entries: BTreeMap<String, String>,
}

fn settings_file() -> io::Result<PathBuf> {
    let config_home = env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .filter(|home| home.is_absolute())
                .map(|home| home.join(".config"))
        })
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "no absolute XDG_CONFIG_HOME or HOME directory is available",
            )
        })?;

    Ok(config_home.join("OpenBangla").join("Keyboard.conf"))
}

fn read_qsettings_values() -> ParsedSettings {
    let file = match settings_file() {
        Ok(file) => file,
        Err(_) => return ParsedSettings::default(),
    };
    let bytes = match fs::read(file) {
        Ok(bytes) => bytes,
        Err(_) => return ParsedSettings::default(),
    };
    let contents = decode_file_bytes(&bytes);
    parse_qsettings(&contents)
}

fn decode_file_bytes(bytes: &[u8]) -> String {
    let bytes = if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
        &bytes[3..]
    } else {
        bytes
    };
    match std::str::from_utf8(bytes) {
        Ok(contents) => contents.to_owned(),
        Err(_) => bytes.iter().map(|byte| char::from(*byte)).collect(),
    }
}

fn parse_qsettings(contents: &str) -> ParsedSettings {
    let mut parsed = ParsedSettings::default();
    let mut section = String::new();
    let mut position = 0;

    while let Some((start, end, equals)) = next_ini_line(contents, &mut position) {
        let line = contents[start..end].trim();
        if line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            if let Some(close) = line.find(']') {
                let raw_section = line[1..close].trim();
                if raw_section.eq_ignore_ascii_case("general") {
                    section.clear();
                } else if raw_section.eq_ignore_ascii_case("%general") {
                    section = raw_section[1..].to_owned();
                } else {
                    section = decode_key(raw_section);
                }
            }
            continue;
        }
        let Some(equals) = equals else {
            continue;
        };
        let key_end = trim_end_spaces(contents, start, equals);
        let key = decode_key(&contents[start..key_end]);
        let full_key = if section.is_empty() {
            key
        } else {
            format!("{section}/{key}")
        };
        let raw_value = &contents[equals + 1..end];
        if KNOWN_KEYS.contains(&full_key.as_str()) {
            parsed.values.insert(full_key, decode_qt_value(raw_value));
        } else {
            // Keep the original encoded value, including Qt string-list and
            // variant representations that this crate does not interpret.
            parsed
                .unknown_entries
                .insert(full_key, raw_value.to_owned());
        }
    }

    parsed
}

/// Return the next logical INI line, including quoted multiline values.
/// The returned ranges exclude comments and the line terminator.
fn next_ini_line(contents: &str, position: &mut usize) -> Option<(usize, usize, Option<usize>)> {
    let bytes = contents.as_bytes();
    while *position < bytes.len() {
        while *position < bytes.len() && matches!(bytes[*position], b' ' | b'\t' | b'\n' | b'\r') {
            *position += 1;
        }
        if *position >= bytes.len() {
            return None;
        }

        let start = *position;
        let mut index = start;
        let mut in_quotes = false;
        let mut equals = None;
        let mut value_end = None;
        while index < bytes.len() {
            match bytes[index] {
                b'\\' => {
                    index += 1;
                    if index < bytes.len() {
                        if matches!(bytes[index], b'\n' | b'\r') {
                            let first = bytes[index];
                            index += 1;
                            if index < bytes.len()
                                && ((first == b'\r' && bytes[index] == b'\n')
                                    || (first == b'\n' && bytes[index] == b'\r'))
                            {
                                index += 1;
                            }
                        } else {
                            index += 1;
                        }
                    }
                }
                b'"' => {
                    in_quotes = !in_quotes;
                    index += 1;
                }
                b'=' if !in_quotes && equals.is_none() => {
                    equals = Some(index);
                    index += 1;
                }
                b';' if !in_quotes => {
                    value_end = Some(index);
                    while index < bytes.len() && !matches!(bytes[index], b'\n' | b'\r') {
                        index += 1;
                    }
                    break;
                }
                b'\n' | b'\r' if !in_quotes => break,
                _ => index += 1,
            }
        }

        let end = value_end.unwrap_or(index);
        if index < bytes.len() {
            if bytes[index] == b'\r' {
                index += 1;
                if index < bytes.len() && bytes[index] == b'\n' {
                    index += 1;
                }
            } else {
                index += 1;
            }
        }
        *position = index;
        if end > start {
            return Some((start, end, equals));
        }
    }
    None
}

fn trim_end_spaces(contents: &str, start: usize, end: usize) -> usize {
    let bytes = contents.as_bytes();
    let mut end = end;
    while end > start && matches!(bytes[end - 1], b' ' | b'\t') {
        end -= 1;
    }
    end
}

fn decode_key(key: &str) -> String {
    let bytes = key.as_bytes();
    let mut units = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => {
                units.push(u16::from(b'/'));
                index += 1;
            }
            b'%' => {
                let (digits, start) = if index + 1 < bytes.len() && bytes[index + 1] == b'U' {
                    (4, index + 2)
                } else {
                    (2, index + 1)
                };
                if start + digits <= bytes.len()
                    && bytes[start..start + digits]
                        .iter()
                        .all(|byte| byte.is_ascii_hexdigit())
                {
                    let mut value = 0u16;
                    for byte in &bytes[start..start + digits] {
                        value = (value << 4) | u16::from(hex_value(*byte));
                    }
                    units.push(value);
                    index = start + digits;
                } else {
                    units.push(u16::from(b'%'));
                    index += 1;
                }
            }
            _ => {
                let character = key[index..].chars().next().unwrap();
                push_character(&mut units, character);
                index += character.len_utf8();
            }
        }
    }
    String::from_utf16_lossy(&units)
}

fn encode_key(key: &str) -> String {
    let mut encoded = String::new();
    for unit in key.encode_utf16() {
        if unit == u16::from(b'/') {
            encoded.push('\\');
        } else if unit <= 0x7f
            && (char::from_u32(u32::from(unit))
                .unwrap()
                .is_ascii_alphanumeric()
                || matches!(unit, 95 | 45 | 46))
        {
            encoded.push(char::from_u32(u32::from(unit)).unwrap());
        } else if unit <= 0xff {
            encoded.push_str(&format!("%{unit:02X}"));
        } else {
            encoded.push_str(&format!("%U{unit:04X}"));
        }
    }
    encoded
}

fn decode_qt_value(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut index = 0;
    skip_spaces(bytes, &mut index);
    let mut current = Vec::new();
    let mut items = Vec::new();
    let mut in_quotes = false;
    let mut current_value_is_quoted = false;
    let mut is_list = false;

    while index < bytes.len() {
        match bytes[index] {
            b'\\' => {
                index += 1;
                if index >= bytes.len() {
                    break;
                }
                let escaped = bytes[index];
                index += 1;
                match escaped {
                    b'a' => current.push(7),
                    b'b' => current.push(8),
                    b'f' => current.push(12),
                    b'n' => current.push(u16::from(b'\n')),
                    b'r' => current.push(u16::from(b'\r')),
                    b't' => current.push(u16::from(b'\t')),
                    b'v' => current.push(11),
                    b'"' => current.push(u16::from(b'"')),
                    b'?' => current.push(u16::from(b'?')),
                    b'\'' => current.push(u16::from(b'\'')),
                    b'\\' => current.push(u16::from(b'\\')),
                    b'x' => {
                        let mut value = 0u32;
                        let mut digits = 0;
                        while index < bytes.len() && bytes[index].is_ascii_hexdigit() {
                            value = (value << 4) | u32::from(hex_value(bytes[index]));
                            digits += 1;
                            index += 1;
                        }
                        if digits > 0 {
                            current.push(value as u16);
                        }
                    }
                    b'0'..=b'7' => {
                        let mut value = u32::from(escaped - b'0');
                        while index < bytes.len() && matches!(bytes[index], b'0'..=b'7') {
                            value = (value << 3) | u32::from(bytes[index] - b'0');
                            index += 1;
                        }
                        current.push(value as u16);
                    }
                    b'\n' | b'\r' => {
                        if index < bytes.len()
                            && ((escaped == b'\r' && bytes[index] == b'\n')
                                || (escaped == b'\n' && bytes[index] == b'\r'))
                        {
                            index += 1;
                        }
                    }
                    _ => {}
                }
            }
            b'"' => {
                in_quotes = !in_quotes;
                current_value_is_quoted = true;
                index += 1;
                if !in_quotes {
                    skip_spaces(bytes, &mut index);
                }
            }
            b',' if !in_quotes => {
                if !current_value_is_quoted {
                    trim_trailing_spaces(&mut current);
                }
                if !is_list {
                    is_list = true;
                    items.clear();
                }
                items.push(String::from_utf16_lossy(&current));
                current.clear();
                current_value_is_quoted = false;
                index += 1;
                skip_spaces(bytes, &mut index);
            }
            _ => {
                let character = raw[index..].chars().next().unwrap();
                push_character(&mut current, character);
                index += character.len_utf8();
            }
        }
    }

    if !current_value_is_quoted {
        trim_trailing_spaces(&mut current);
    }
    items.push(String::from_utf16_lossy(&current));
    let decoded = if is_list {
        items.join(", ")
    } else {
        items.pop().unwrap_or_default()
    };
    decode_qt_variant(decoded)
}

fn decode_qt_variant(value: String) -> String {
    if let Some(rest) = value.strip_prefix("@@") {
        return format!("@{rest}");
    }
    if value.starts_with("@String(") && value.ends_with(')') {
        return value[8..value.len() - 1].to_owned();
    }
    value
}

fn encode_qt_variant_string(value: &str) -> String {
    let mut variant = String::new();
    if value.contains('\0') {
        variant.push_str("@String(");
        variant.push_str(value);
        variant.push(')');
    } else {
        if value.starts_with('@') {
            variant.push('@');
        }
        variant.push_str(value);
    }
    encode_qt_string(&variant)
}

fn encode_qt_string(value: &str) -> String {
    let mut needs_quotes = false;
    let mut escape_next_if_digit = false;
    let mut encoded = String::new();

    for unit in value.encode_utf16() {
        if matches!(unit, 59 | 44 | 61) {
            needs_quotes = true;
        }
        if escape_next_if_digit && is_hex_digit(unit) {
            encoded.push_str(&format!("\\x{unit:x}"));
            continue;
        }
        escape_next_if_digit = false;

        match unit {
            0 => {
                encoded.push_str("\\0");
                escape_next_if_digit = true;
            }
            7 => encoded.push_str("\\a"),
            8 => encoded.push_str("\\b"),
            12 => encoded.push_str("\\f"),
            10 => encoded.push_str("\\n"),
            13 => encoded.push_str("\\r"),
            9 => encoded.push_str("\\t"),
            11 => encoded.push_str("\\v"),
            34 | 92 => {
                encoded.push('\\');
                encoded.push(char::from_u32(u32::from(unit)).unwrap());
            }
            _ if unit <= 0x1f || unit >= 0x7f => {
                encoded.push_str(&format!("\\x{unit:x}"));
                escape_next_if_digit = true;
            }
            _ => encoded.push(char::from_u32(u32::from(unit)).unwrap()),
        }
    }

    if needs_quotes || encoded.starts_with(' ') || encoded.ends_with(' ') {
        format!("\"{encoded}\"")
    } else {
        encoded
    }
}

fn push_character(units: &mut Vec<u16>, character: char) {
    let mut buffer = [0u16; 2];
    units.extend_from_slice(character.encode_utf16(&mut buffer));
}

fn skip_spaces(bytes: &[u8], index: &mut usize) {
    while *index < bytes.len() && matches!(bytes[*index], b' ' | b'\t') {
        *index += 1;
    }
}

fn trim_trailing_spaces(units: &mut Vec<u16>) {
    while units.last().is_some_and(|unit| matches!(*unit, 32 | 9)) {
        units.pop();
    }
}

fn is_hex_digit(unit: u16) -> bool {
    matches!(unit, 48..=57 | 65..=70 | 97..=102)
}

fn hex_value(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        b'A'..=b'F' => byte - b'A' + 10,
        _ => 0,
    }
}

fn bool_value(values: &BTreeMap<String, String>, key: &str, default: bool) -> bool {
    values
        .get(key)
        .and_then(|value| parse_bool(value))
        .unwrap_or(default)
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn bool_string(value: bool) -> String {
    if value { "true" } else { "false" }.to_owned()
}

fn parse_point(value: &str) -> Option<(i32, i32)> {
    let coordinates = value.strip_prefix("@Point(")?.strip_suffix(')')?;
    let mut parts = coordinates.split_whitespace();
    let x = parts.next()?.parse().ok()?;
    let y = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((x, y))
}

fn point_string(point: (i32, i32)) -> String {
    format!("@Point({} {})", point.0, point.1)
}

fn write_entries(entries: &BTreeMap<String, String>) -> String {
    let mut groups: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for (full_key, value) in entries {
        let (section, key) = match full_key.split_once('/') {
            Some((section, key)) => (section, key),
            None => ("", full_key.as_str()),
        };
        groups
            .entry(section.to_owned())
            .or_default()
            .insert(key.to_owned(), value.clone());
    }

    let mut output = String::new();
    for (section, entries) in groups {
        if !output.is_empty() {
            output.push('\n');
        }
        if section.is_empty() {
            output.push_str("[General]\n");
        } else if section.eq_ignore_ascii_case("general") {
            output.push_str("[%General]\n");
        } else {
            output.push_str(&format!("[{}]\n", encode_key(&section)));
        }
        for (key, value) in entries {
            output.push_str(&encode_key(&key));
            output.push('=');
            output.push_str(&value);
            output.push('\n');
        }
    }
    output
}

fn atomic_write(file: &Path, contents: &str) -> io::Result<()> {
    let parent = file.parent().unwrap_or_else(|| Path::new("."));
    let name = file
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("settings");
    let permissions = match fs::metadata(file) {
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
                    handle.write_all(contents.as_bytes())?;
                    handle.sync_all()?;
                    drop(handle);
                    fs::rename(&temporary, file)?;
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
        "could not allocate a temporary settings file",
    ))
}
