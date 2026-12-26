use std::{
    env, fmt, fs, io,
    path::{Component, Path, PathBuf},
};

use crate::paths::quote_command_argument;

/// Locations used by the companion data installer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallOptions {
    pub prefix: PathBuf,
    pub destdir: Option<PathBuf>,
}

/// An error encountered while installing the companion data files.
#[derive(Debug)]
pub enum InstallError {
    Io(io::Error),
    InvalidPrefix(PathBuf),
    InvalidDestination(PathBuf),
    MissingExecutable(PathBuf),
}

impl fmt::Display for InstallError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "could not install data: {error}"),
            Self::InvalidPrefix(prefix) => write!(
                formatter,
                "installation prefix must be absolute and normalized, contain valid UTF-8 and desktop metadata characters, and contain no template placeholders: {}",
                prefix.display()
            ),
            Self::InvalidDestination(path) => write!(
                formatter,
                "installation destination escapes the staging directory or contains unsupported path components: {}",
                path.display()
            ),
            Self::MissingExecutable(path) => write!(
                formatter,
                "required application executable is missing: {}; expected ibus-openbangla and openbangla-gui beside openbangla-keyboard-install",
                path.display()
            ),
        }
    }
}

impl std::error::Error for InstallError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::InvalidPrefix(_) | Self::InvalidDestination(_) | Self::MissingExecutable(_) => {
                None
            }
        }
    }
}

impl From<io::Error> for InstallError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

const APPLICATION_BINARIES: &[&str] = &["ibus-openbangla", "openbangla-gui"];

const LAYOUT_FILES: &[(&str, &[u8])] = &[
    (
        "avrophonetic.json",
        include_bytes!("../data/avrophonetic.json"),
    ),
    ("Borno.json", include_bytes!("../data/Borno.json")),
    ("Avro_Easy.json", include_bytes!("../data/Avro_Easy.json")),
    (
        "Munir_Optima.json",
        include_bytes!("../data/Munir_Optima.json"),
    ),
    (
        "National_Jatiya.json",
        include_bytes!("../data/National_Jatiya.json"),
    ),
    ("Probhat.json", include_bytes!("../data/Probhat.json")),
];

const DATA_FILES: &[(&str, &[u8])] = &[
    (
        "autocorrect.json",
        include_bytes!("../data/autocorrect.json"),
    ),
    ("dictionary.json", include_bytes!("../data/dictionary.json")),
    ("suffix.json", include_bytes!("../data/suffix.json")),
    ("regex.json", include_bytes!("../data/regex.json")),
];

const ICON_FILES: &[(&str, &[u8])] = &[
    (
        "share/openbangla-keyboard/icons/OpenBangla-Keyboard.png",
        include_bytes!("../data/32.png"),
    ),
    (
        "share/pixmaps/openbangla-keyboard.png",
        include_bytes!("../data/1024.png"),
    ),
    (
        "share/icons/hicolor/16x16/apps/openbangla-keyboard.png",
        include_bytes!("../data/16.png"),
    ),
    (
        "share/icons/hicolor/32x32/apps/openbangla-keyboard.png",
        include_bytes!("../data/32.png"),
    ),
    (
        "share/icons/hicolor/48x48/apps/openbangla-keyboard.png",
        include_bytes!("../data/48.png"),
    ),
    (
        "share/icons/hicolor/128x128/apps/openbangla-keyboard.png",
        include_bytes!("../data/128.png"),
    ),
    (
        "share/icons/hicolor/512x512/apps/openbangla-keyboard.png",
        include_bytes!("../data/512.png"),
    ),
    (
        "share/icons/hicolor/1024x1024/apps/openbangla-keyboard.png",
        include_bytes!("../data/1024.png"),
    ),
];

/// Install data and copy the application binaries beside the running helper.
///
/// `destdir` stages the installation below a directory without changing the
/// prefix written into the desktop and iBus metadata.
pub fn install(options: &InstallOptions) -> Result<(), InstallError> {
    let executable = env::current_exe()?;
    let executable_dir = executable.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "current executable has no parent directory",
        )
    })?;
    install_with_executable_dir(options, executable_dir)
}

/// Install using a specific directory containing the sibling applications.
///
/// This is useful for packaging and tests; normal helper execution uses
/// [`install`], which locates the directory through `current_exe()`.
#[doc(hidden)]
pub fn install_with_executable_dir(
    options: &InstallOptions,
    executable_dir: &Path,
) -> Result<(), InstallError> {
    let data_dir = metadata_data_dir(options)?;

    // Check both inputs before writing anything so a missing sibling cannot
    // leave a partially installed data tree.
    for name in APPLICATION_BINARIES {
        let source = executable_dir.join(name);
        if !source.is_file() {
            return Err(InstallError::MissingExecutable(source));
        }
    }

    let xml_data_dir = escape_xml(&data_dir);
    let ibus_executable = format!("{data_dir}/ibus-openbangla");
    let ibus_executable = escape_xml(&quote_command_argument(&ibus_executable));
    let ibus_xml = include_str!("../data/openbangla.xml.in")
        .replace("@PROJECT_VERSION@", env!("CARGO_PKG_VERSION"))
        .replace("@PROJECT_DATADIR@/ibus-openbangla", &ibus_executable)
        .replace("@PROJECT_DATADIR@", &xml_data_dir);
    let desktop_executable = format!("{data_dir}/openbangla-gui");
    let desktop = include_str!("../data/openbangla-keyboard.desktop.in").replace(
        "@PROJECT_DATADIR@/openbangla-gui",
        &desktop_exec_argument(&desktop_executable),
    );

    for (name, contents) in LAYOUT_FILES {
        write_file(
            options,
            Path::new("share/openbangla-keyboard/layouts").join(name),
            contents,
        )?;
    }
    for (name, contents) in DATA_FILES {
        write_file(
            options,
            Path::new("share/openbangla-keyboard/data").join(name),
            contents,
        )?;
    }
    for (name, contents) in ICON_FILES {
        write_file(options, Path::new(name), contents)?;
    }

    write_file(
        options,
        Path::new("share/ibus/component/openbangla.xml"),
        ibus_xml.as_bytes(),
    )?;
    write_file(
        options,
        Path::new("share/applications/openbangla-keyboard.desktop"),
        desktop.as_bytes(),
    )?;
    write_file(
        options,
        Path::new("share/metainfo/io.github.openbangla.keyboard.metainfo.xml"),
        include_bytes!("../data/io.github.openbangla.keyboard.metainfo.xml"),
    )?;

    for name in APPLICATION_BINARIES {
        copy_executable(options, executable_dir, name)?;
    }

    Ok(())
}

fn metadata_data_dir(options: &InstallOptions) -> Result<String, InstallError> {
    validate_prefix(&options.prefix)?;
    let data_dir_path = options.prefix.join("share/openbangla-keyboard");
    let data_dir = data_dir_path
        .to_str()
        .ok_or_else(|| InstallError::InvalidPrefix(options.prefix.clone()))?;

    // Reject template placeholders so replacement can never re-substitute
    // text originating in the prefix. Desktop Exec paths also cannot contain
    // '='; the other rejected characters need format-specific backslash
    // escaping. XML escaping and quoting handle the remaining metadata values.
    if data_dir.contains("@PROJECT_")
        || data_dir
            .chars()
            .any(|c| c.is_control() || matches!(c, '=' | '"' | '\\' | '`' | '$'))
    {
        return Err(InstallError::InvalidPrefix(options.prefix.clone()));
    }
    Ok(data_dir.to_owned())
}

fn escape_xml(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            _ => escaped.push(c),
        }
    }
    escaped
}

fn desktop_exec_argument(value: &str) -> String {
    let escaped = value.replace('%', "%%");
    if value.chars().any(is_desktop_reserved) {
        format!("\"{escaped}\"")
    } else {
        escaped
    }
}

fn is_desktop_reserved(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '"' | '\''
                | '\\'
                | '>'
                | '<'
                | '~'
                | '|'
                | '&'
                | ';'
                | '$'
                | '*'
                | '?'
                | '#'
                | '('
                | ')'
                | '`'
                | '!'
                | '['
                | ']'
        )
}

fn has_only_normal_raw_segments(path: &Path) -> bool {
    path.to_str().is_some_and(|text| {
        text.split(std::path::MAIN_SEPARATOR)
            .all(|segment| segment != "." && segment != "..")
    })
}

fn validate_prefix(prefix: &Path) -> Result<(), InstallError> {
    let valid = prefix.is_absolute()
        && has_only_normal_raw_segments(prefix)
        && prefix
            .components()
            .all(|component| matches!(component, Component::RootDir | Component::Normal(_)));
    if valid {
        Ok(())
    } else {
        Err(InstallError::InvalidPrefix(prefix.to_path_buf()))
    }
}

fn validate_destination_path(path: &Path) -> Result<PathBuf, InstallError> {
    let valid = !path.as_os_str().is_empty()
        && has_only_normal_raw_segments(path)
        && path
            .components()
            .all(|component| matches!(component, Component::RootDir | Component::Normal(_)));
    if !valid {
        return Err(InstallError::InvalidDestination(path.to_path_buf()));
    }
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(env::current_dir().map_err(InstallError::Io)?.join(path))
    }
}

fn containment_root(options: &InstallOptions) -> Result<PathBuf, InstallError> {
    match options.destdir.as_ref() {
        Some(destdir) => validate_destination_path(destdir),
        None => Ok(options.prefix.clone()),
    }
}

/// Canonicalize the existing part of a path and append components which do
/// not exist yet. symlink_metadata distinguishes a missing component from a
/// dangling symlink, which must not be treated as a safe missing directory.
fn canonicalize_allow_missing(path: &Path) -> io::Result<PathBuf> {
    let mut missing = Vec::new();
    let mut current = path.to_path_buf();
    loop {
        match fs::symlink_metadata(&current) {
            Ok(_) => {
                let mut canonical = fs::canonicalize(&current)?;
                for component in missing.iter().rev() {
                    canonical.push(component);
                }
                return Ok(canonical);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let name = current.file_name().ok_or_else(|| {
                    io::Error::new(io::ErrorKind::NotFound, "path has no final component")
                })?;
                missing.push(name.to_os_string());
                if !current.pop() {
                    return Err(error);
                }
            }
            Err(error) => return Err(error),
        }
    }
}

fn ensure_destination_contained(destination: &Path, root: &Path) -> Result<(), InstallError> {
    let canonical_destination =
        canonicalize_allow_missing(destination).map_err(InstallError::Io)?;
    let canonical_root = canonicalize_allow_missing(root).map_err(InstallError::Io)?;
    if canonical_destination.starts_with(&canonical_root) {
        Ok(())
    } else {
        Err(InstallError::InvalidDestination(destination.to_path_buf()))
    }
}

fn destination_path(
    options: &InstallOptions,
    relative: impl AsRef<Path>,
) -> Result<PathBuf, InstallError> {
    validate_prefix(&options.prefix)?;
    let relative = relative.as_ref();
    if relative.is_absolute()
        || !has_only_normal_raw_segments(relative)
        || relative
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(InstallError::InvalidDestination(relative.to_path_buf()));
    }

    let containment_root = containment_root(options)?;
    let root = match options.destdir.as_ref() {
        Some(_) => {
            let prefix = options.prefix.strip_prefix("/").unwrap_or(&options.prefix);
            containment_root.join(prefix)
        }
        None => options.prefix.clone(),
    };
    let destination = root.join(relative);
    let inside_root = destination.starts_with(&root);
    let inside_destdir = destination.starts_with(&containment_root);
    if !inside_root
        || !inside_destdir
        || destination
            .components()
            .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(InstallError::InvalidDestination(destination));
    }
    ensure_destination_contained(&destination, &containment_root)?;
    Ok(destination)
}

fn write_file(
    options: &InstallOptions,
    relative: impl AsRef<Path>,
    contents: &[u8],
) -> Result<(), InstallError> {
    let destination = destination_path(options, relative)?;
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    ensure_destination_contained(&destination, &containment_root(options)?)?;
    fs::write(destination, contents)?;
    Ok(())
}

fn copy_executable(
    options: &InstallOptions,
    executable_dir: &Path,
    name: &str,
) -> Result<(), InstallError> {
    let source = executable_dir.join(name);
    let destination = destination_path(options, Path::new("share/openbangla-keyboard").join(name))?;
    if source == destination {
        return Ok(());
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    ensure_destination_contained(&destination, &containment_root(options)?)?;
    fs::copy(source, destination)?;
    Ok(())
}
