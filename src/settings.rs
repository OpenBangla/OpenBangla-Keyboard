use std::{collections::BTreeMap, env, fmt, fs, io, path::PathBuf};

use crate::paths::Paths;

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
        }
    }
}

impl Settings {
    /// Load settings from the same per-user QSettings file as the C++ app.
    /// Missing or unreadable values retain the legacy defaults.
    pub fn load() -> Settings {
        let values = read_qsettings_values();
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

        settings
    }

    /// Save all legacy keys in QSettings' native INI-style format.
    pub fn save(&self) -> Result<(), SettingsError> {
        let layout_path = self
            .layout_path
            .to_str()
            .ok_or_else(|| SettingsError::InvalidPath(self.layout_path.clone()))?;
        let mut output = String::new();

        write_group(
            &mut output,
            "layout",
            &[
                ("name", encode_string(&self.layout_name)),
                ("path", encode_string(layout_path)),
            ],
        );
        write_group(
            &mut output,
            "settings",
            &[
                (
                    "EnterKeyClosesPrevWin",
                    bool_string(self.enter_key_closes_prev_win),
                ),
                ("UpdateCheck", bool_string(self.update_check)),
                (
                    "PreviousUserDataRemains",
                    bool_string(self.previous_user_data_remains),
                ),
            ],
        );
        write_group(
            &mut output,
            "settings/FixedLayout",
            &[
                ("ShowPrevWin", bool_string(self.show_prev_win_fixed)),
                ("AutoVowelForm", bool_string(self.auto_vowel_form_fixed)),
                ("AutoChandraPos", bool_string(self.auto_chandra_pos_fixed)),
                ("TraditionalKar", bool_string(self.traditional_kar_fixed)),
                ("NumberPad", bool_string(self.number_pad_fixed)),
                ("OldReph", bool_string(self.old_reph)),
            ],
        );
        write_group(
            &mut output,
            "settings/CandidateWin",
            &[
                ("Horizontal", bool_string(self.candidate_win_horizontal)),
                ("Phonetic", bool_string(self.show_cw_phonetic)),
            ],
        );
        write_group(
            &mut output,
            "settings/PreviewWin",
            &[(
                "IncludeEnglishPhonetic",
                bool_string(self.include_english_prev_win),
            )],
        );
        write_group(
            &mut output,
            "window/positions",
            &[
                ("TopBar", point_string(self.top_bar_window_position)),
                (
                    "LayoutViewer",
                    point_string(self.layout_viewer_window_position),
                ),
            ],
        );

        let file = settings_file();
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(file, output)?;
        Ok(())
    }

    /// Translate the saved options to the Rust API exposed by current riti.
    pub fn to_riti_config(&self) -> Result<riti::config::Config, ConfigError> {
        Paths::ensure_user_dirs()?;
        let mut config = riti::config::Config::default();

        // Current riti identifies its built-in Avro method by this name. A
        // filesystem path would select its fixed-layout implementation instead.
        let layout = if self.layout_name == "Avro Phonetic" {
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

        let user_dir = Paths::user_data_dir();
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

fn settings_file() -> PathBuf {
    let config_home = env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(|home| PathBuf::from(home).join(".config"))
        })
        .unwrap_or_else(|| PathBuf::from(".config"));

    config_home.join("OpenBangla").join("Keyboard.conf")
}

fn read_qsettings_values() -> BTreeMap<String, String> {
    let contents = match fs::read_to_string(settings_file()) {
        Ok(contents) => contents,
        Err(_) => return BTreeMap::new(),
    };
    parse_qsettings(&contents)
}

fn parse_qsettings(contents: &str) -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    let mut section = String::new();

    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_owned();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let full_key = if section.is_empty() || section == "General" {
            key.to_owned()
        } else {
            format!("{section}/{key}")
        };
        values.insert(full_key, decode_string(value.trim()));
    }

    values
}

fn decode_string(value: &str) -> String {
    if value.len() < 2 || !value.starts_with('"') || !value.ends_with('"') {
        return value.to_owned();
    }

    let mut decoded = String::new();
    let mut chars = value[1..value.len() - 1].chars();
    while let Some(character) = chars.next() {
        if character != '\\' {
            decoded.push(character);
            continue;
        }
        match chars.next() {
            Some('n') => decoded.push('\n'),
            Some('r') => decoded.push('\r'),
            Some('t') => decoded.push('\t'),
            Some('\\') => decoded.push('\\'),
            Some('"') => decoded.push('"'),
            Some(other) => decoded.push(other),
            None => decoded.push('\\'),
        }
    }
    decoded
}

fn encode_string(value: &str) -> String {
    let first_is_whitespace = value
        .chars()
        .next()
        .map(char::is_whitespace)
        .unwrap_or(false);
    let last_is_whitespace = value
        .chars()
        .last()
        .map(char::is_whitespace)
        .unwrap_or(false);
    let needs_quotes = value.is_empty()
        || value.starts_with('@')
        || first_is_whitespace
        || last_is_whitespace
        || value
            .chars()
            .any(|character| matches!(character, '\n' | '\r' | '\t' | '"' | '\\'));

    if !needs_quotes {
        return value.to_owned();
    }

    let mut encoded = String::from("\"");
    for character in value.chars() {
        match character {
            '\\' => encoded.push_str("\\\\"),
            '"' => encoded.push_str("\\\""),
            '\n' => encoded.push_str("\\n"),
            '\r' => encoded.push_str("\\r"),
            '\t' => encoded.push_str("\\t"),
            other => encoded.push(other),
        }
    }
    encoded.push('"');
    encoded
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

fn write_group(output: &mut String, group: &str, entries: &[(&str, String)]) {
    if !output.is_empty() {
        output.push('\n');
    }
    output.push_str(&format!("[{group}]\n"));
    for (key, value) in entries {
        output.push_str(key);
        output.push('=');
        output.push_str(value);
        output.push('\n');
    }
}
