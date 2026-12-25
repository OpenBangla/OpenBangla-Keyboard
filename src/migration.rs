use std::{
    fmt, fs, io,
    path::{Path, PathBuf},
};

use crate::{
    conversion::{atomic_write, convert_layout_format, ConversionError},
    settings::Settings,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MigrationReport {
    /// Destination paths for the legacy data files that were copied.
    pub copied_files: Vec<PathBuf>,
    /// Destination paths for layouts converted from the old JSON format.
    pub converted_layouts: Vec<PathBuf>,
    /// Whether the legacy directory was removed after a successful migration.
    pub legacy_dir_removed: bool,
}

#[derive(Debug)]
pub enum MigrationError {
    Io(io::Error),
    Conversion(ConversionError),
    UnhandledEntries(Vec<PathBuf>),
}

impl fmt::Display for MigrationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "legacy migration I/O error: {error}"),
            Self::Conversion(error) => {
                write!(formatter, "legacy layout conversion failed: {error}")
            }
            Self::UnhandledEntries(paths) => write!(
                formatter,
                "legacy migration refused cleanup; unhandled entries remain: {paths:?}"
            ),
        }
    }
}

impl std::error::Error for MigrationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Conversion(error) => Some(error),
            Self::UnhandledEntries(_) => None,
        }
    }
}

impl From<io::Error> for MigrationError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<ConversionError> for MigrationError {
    fn from(error: ConversionError) -> Self {
        Self::Conversion(error)
    }
}

/// Migrate data from `home/.OpenBangla-Keyboard` into the XDG user directory.
///
/// The legacy directory is removed only after every copy and layout conversion
/// succeeds. The completion flag is changed in memory on success; the caller
/// can persist it with `Settings::save` as part of application startup.
pub fn migrate_legacy(
    home: &Path,
    user: &Path,
    settings: &mut Settings,
) -> Result<MigrationReport, MigrationError> {
    let mut report = MigrationReport::default();
    if !settings.previous_user_data_remains {
        return Ok(report);
    }

    let legacy = home.join(".OpenBangla-Keyboard");
    match fs::metadata(&legacy) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => {
            return Err(MigrationError::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "legacy OpenBangla data path is not a directory",
            )))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(report),
        Err(error) => return Err(MigrationError::Io(error)),
    }

    let unhandled = unhandled_entries(&legacy)?;
    if !unhandled.is_empty() {
        return Err(MigrationError::UnhandledEntries(unhandled));
    }

    // Do not remove anything in this function until all of these steps have
    // succeeded. In particular, conversion errors leave the source untouched.
    for file_name in ["phonetic-candidate-selection.json", "autocorrect.json"] {
        let source = legacy.join(file_name);
        let destination = user.join(file_name);
        if copy_if_present(&source, &destination)? {
            report.copied_files.push(destination);
        }
    }

    let layouts_directory = legacy.join("Layouts");
    for source in json_files(&layouts_directory)? {
        let destination = convert_layout_format(&source, &user.join("layouts"))?;
        report.converted_layouts.push(destination);
    }

    fs::remove_dir_all(&legacy)?;
    settings.previous_user_data_remains = false;
    report.legacy_dir_removed = true;
    Ok(report)
}

fn unhandled_entries(legacy: &Path) -> io::Result<Vec<PathBuf>> {
    let mut unhandled = Vec::new();
    for entry in fs::read_dir(legacy)? {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        match entry.file_name().to_str() {
            Some("phonetic-candidate-selection.json") | Some("autocorrect.json")
                if file_type.is_file() => {}
            Some("Layouts") if file_type.is_dir() => {
                for layout_entry in fs::read_dir(&path)? {
                    let layout_entry = layout_entry?;
                    let layout_path = layout_entry.path();
                    let is_direct_json = layout_entry.file_type()?.is_file()
                        && layout_path.extension().and_then(|value| value.to_str()) == Some("json");
                    if !is_direct_json {
                        unhandled.push(layout_path);
                    }
                }
            }
            _ => unhandled.push(path),
        }
    }
    Ok(unhandled)
}

fn copy_if_present(source: &Path, destination: &Path) -> io::Result<bool> {
    let contents = match fs::read(source) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    atomic_write(destination, &contents)?;
    Ok(true)
}

fn json_files(directory: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|value| value.to_str()) == Some("json") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}
