use std::{
    env, fmt, fs, io,
    io::Write,
    path::{Component, Path, PathBuf},
};

#[cfg(target_os = "linux")]
use std::{
    ffi::CString,
    os::raw::{c_char, c_int, c_uint},
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawFd, FromRawFd, RawFd},
    },
};

use crate::paths::quote_command_argument;

/// Locations used by the companion data installer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallOptions {
    pub prefix: PathBuf,
    pub destdir: Option<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DestinationTrust {
    Untrusted,
    Trusted,
}

/// An error encountered while installing the companion data files.
#[derive(Debug)]
pub enum InstallError {
    Io(io::Error),
    InvalidPrefix(PathBuf),
    InvalidDestination(PathBuf),
    UntrustedDestination(PathBuf),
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
            Self::UntrustedDestination(path) => write!(
                formatter,
                "destination requires an explicit trusted-destination assertion because concurrent renames cannot be contained safely: {}",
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
            Self::InvalidPrefix(_)
            | Self::InvalidDestination(_)
            | Self::UntrustedDestination(_)
            | Self::MissingExecutable(_) => None,
        }
    }
}

impl From<io::Error> for InstallError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

const APPLICATION_BINARIES: &[&str] = &["ibus-openbangla", "openbangla-gui"];

#[cfg(target_os = "linux")]
extern "C" {
    fn openat(dirfd: c_int, pathname: *const c_char, flags: c_int, ...) -> c_int;
    fn mkdirat(dirfd: c_int, pathname: *const c_char, mode: c_uint) -> c_int;
}

#[cfg(target_os = "linux")]
const O_RDONLY: c_int = 0;
#[cfg(target_os = "linux")]
const O_WRONLY: c_int = 1;
#[cfg(target_os = "linux")]
const O_CREAT: c_int = 0o100;
#[cfg(target_os = "linux")]
const O_TRUNC: c_int = 0o1000;
#[cfg(target_os = "linux")]
const O_NOFOLLOW: c_int = 0o400000;
#[cfg(target_os = "linux")]
const O_DIRECTORY: c_int = 0o200000;
#[cfg(target_os = "linux")]
const O_CLOEXEC: c_int = 0o2000000;
#[cfg(target_os = "linux")]
const ELOOP: i32 = 40;

#[cfg(test)]
std::thread_local! {
    static DESTINATION_WRITE_HOOK: std::cell::RefCell<Option<Box<dyn FnMut()>>> =
        const { std::cell::RefCell::new(None) };
    static DESTINATION_ROOT_OPEN_HOOK: std::cell::RefCell<Option<Box<dyn FnMut()>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn run_destination_write_hook() {
    let hook = DESTINATION_WRITE_HOOK.with(|slot| slot.take());
    if let Some(mut hook) = hook {
        hook();
    }
}

#[cfg(test)]
fn run_destination_root_open_hook() {
    let hook = DESTINATION_ROOT_OPEN_HOOK.with(|slot| slot.take());
    if let Some(mut hook) = hook {
        hook();
    }
}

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
/// prefix written into the desktop and iBus metadata. A `destdir` requires
/// [`install_trusted`] because the installer cannot contain concurrent directory
/// renames with unprivileged Linux syscalls alone.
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

/// Install with an explicitly trusted destination.
///
/// The caller must serialize all access to `destdir` and prevent other
/// processes from renaming or replacing it, for example with external
/// serialization or a privileged mount-pinned destination. This is a trust
/// assertion; the installer cannot enforce that contract itself.
pub fn install_trusted(options: &InstallOptions) -> Result<(), InstallError> {
    let executable = env::current_exe()?;
    let executable_dir = executable.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "current executable has no parent directory",
        )
    })?;
    install_trusted_with_executable_dir(options, executable_dir)
}

/// Install using a specific directory containing the sibling applications.
///
/// This is useful for packaging and tests; normal helper execution uses
/// [`install`], which locates the directory through `current_exe()`. This
/// entry point rejects `destdir`; use [`install_trusted_with_executable_dir`]
/// only when the caller provides the serialization contract.
#[doc(hidden)]
pub fn install_with_executable_dir(
    options: &InstallOptions,
    executable_dir: &Path,
) -> Result<(), InstallError> {
    install_with_executable_dir_impl(options, executable_dir, DestinationTrust::Untrusted)
}

/// Install with a specific executable directory and an explicitly trusted
/// destination. See [`install_trusted`] for the caller's serialization contract.
#[doc(hidden)]
pub fn install_trusted_with_executable_dir(
    options: &InstallOptions,
    executable_dir: &Path,
) -> Result<(), InstallError> {
    install_with_executable_dir_impl(options, executable_dir, DestinationTrust::Trusted)
}

fn install_with_executable_dir_impl(
    options: &InstallOptions,
    executable_dir: &Path,
    trust: DestinationTrust,
) -> Result<(), InstallError> {
    if options.destdir.is_some() && trust == DestinationTrust::Untrusted {
        return Err(InstallError::UntrustedDestination(
            options.destdir.clone().unwrap(),
        ));
    }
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
            trust,
        )?;
    }
    for (name, contents) in DATA_FILES {
        write_file(
            options,
            Path::new("share/openbangla-keyboard/data").join(name),
            contents,
            trust,
        )?;
    }
    for (name, contents) in ICON_FILES {
        write_file(options, Path::new(name), contents, trust)?;
    }

    write_file(
        options,
        Path::new("share/ibus/component/openbangla.xml"),
        ibus_xml.as_bytes(),
        trust,
    )?;
    write_file(
        options,
        Path::new("share/applications/openbangla-keyboard.desktop"),
        desktop.as_bytes(),
        trust,
    )?;
    write_file(
        options,
        Path::new("share/metainfo/io.github.openbangla.keyboard.metainfo.xml"),
        include_bytes!("../data/io.github.openbangla.keyboard.metainfo.xml"),
        trust,
    )?;

    for name in APPLICATION_BINARIES {
        copy_executable(options, executable_dir, name, trust)?;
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
    if path.as_os_str().is_empty() || path.to_str().is_none() {
        return Err(InstallError::InvalidDestination(path.to_path_buf()));
    }

    // `.` components are harmless and were accepted by the original CLI.
    // Parent components remain rejected: even a lexically contained `a/../b`
    // can be changed by a concurrent filesystem operation.
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::Normal(segment) => normalized.push(segment),
            Component::CurDir => {}
            Component::ParentDir | Component::Prefix(_) => {
                return Err(InstallError::InvalidDestination(path.to_path_buf()));
            }
        }
    }

    if path.is_absolute() {
        Ok(normalized)
    } else {
        let current_dir = env::current_dir().map_err(InstallError::Io)?;
        if normalized.as_os_str().is_empty() {
            Ok(current_dir)
        } else {
            Ok(current_dir.join(normalized))
        }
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

#[cfg(target_os = "linux")]
fn destination_root_identity(path: &Path) -> io::Result<Option<(u64, u64)>> {
    match fs::metadata(path) {
        Ok(metadata) => Ok(Some((metadata.dev(), metadata.ino()))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(not(target_os = "linux"))]
fn destination_root_identity(_path: &Path) -> io::Result<Option<(u64, u64)>> {
    Ok(None)
}

struct Destination {
    /// The canonical staging root used as the descriptor-relative boundary.
    root: PathBuf,
    /// Device/inode identity captured before any write. A replaced root is
    /// rejected even when it still has the same pathname.
    root_identity: Option<(u64, u64)>,
    /// The destination relative to that root, including the prefix when a
    /// destdir is present.
    relative: PathBuf,
    /// The lexical path retained for diagnostics and source/destination checks.
    path: PathBuf,
}

fn destination_path(
    options: &InstallOptions,
    relative: impl AsRef<Path>,
    trust: DestinationTrust,
) -> Result<Destination, InstallError> {
    if options.destdir.is_some() && trust == DestinationTrust::Untrusted {
        return Err(InstallError::UntrustedDestination(
            options.destdir.clone().unwrap(),
        ));
    }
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
    let canonical_root = canonicalize_allow_missing(&containment_root).map_err(InstallError::Io)?;
    let root_identity = destination_root_identity(&canonical_root).map_err(InstallError::Io)?;
    let relative_to_root = destination
        .strip_prefix(&containment_root)
        .map_err(|_| InstallError::InvalidDestination(destination.clone()))?
        .to_path_buf();
    Ok(Destination {
        root: canonical_root,
        root_identity,
        relative: relative_to_root,
        path: destination,
    })
}

#[cfg(target_os = "linux")]
fn destination_io_error(error: io::Error, path: &Path) -> InstallError {
    if error.raw_os_error() == Some(ELOOP) {
        InstallError::InvalidDestination(path.to_path_buf())
    } else {
        InstallError::Io(error)
    }
}

#[cfg(target_os = "linux")]
fn openat_owned(dirfd: RawFd, path: &Path, flags: c_int, mode: c_uint) -> io::Result<fs::File> {
    let path = CString::new(path.as_os_str().as_bytes()).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "installation path contains a NUL byte",
        )
    })?;
    let fd = unsafe { openat(dirfd, path.as_ptr(), flags, mode) };
    if fd < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(unsafe { fs::File::from_raw_fd(fd) })
    }
}

#[cfg(target_os = "linux")]
fn open_destination_root(
    root: &Path,
    expected_identity: Option<(u64, u64)>,
) -> Result<fs::File, InstallError> {
    // The root was canonicalized during destination validation. Reject a
    // symlink or parent-path replacement before creating anything through it.
    if canonicalize_allow_missing(root)? != root {
        return Err(InstallError::InvalidDestination(root.to_path_buf()));
    }
    fs::create_dir_all(root)?;
    let canonical_root = fs::canonicalize(root)?;
    if canonical_root != root {
        return Err(InstallError::InvalidDestination(root.to_path_buf()));
    }
    let before = fs::metadata(&canonical_root)?;
    if expected_identity.is_some_and(|(dev, ino)| before.dev() != dev || before.ino() != ino) {
        return Err(InstallError::InvalidDestination(root.to_path_buf()));
    }
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)
        .open(&canonical_root)
        .map_err(|error| destination_io_error(error, root))?;
    let after = file.metadata()?;
    if before.dev() != after.dev()
        || before.ino() != after.ino()
        || expected_identity.is_some_and(|(dev, ino)| after.dev() != dev || after.ino() != ino)
    {
        return Err(InstallError::InvalidDestination(root.to_path_buf()));
    }

    // Subsequent operations use this descriptor, not the root pathname.
    let fd_path = PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()));
    let actual_root = fs::canonicalize(fd_path)?;
    if actual_root != canonical_root {
        return Err(InstallError::InvalidDestination(root.to_path_buf()));
    }
    #[cfg(test)]
    run_destination_root_open_hook();
    Ok(file)
}

#[cfg(target_os = "linux")]
fn open_parent_directories(root: &fs::File, parent: &Path) -> Result<fs::File, InstallError> {
    let directory_flags = O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC;
    let mut current = openat_owned(root.as_raw_fd(), Path::new("."), directory_flags, 0)
        .map_err(|error| destination_io_error(error, parent))?;
    for component in parent.components() {
        let Component::Normal(name) = component else {
            return Err(InstallError::InvalidDestination(parent.to_path_buf()));
        };
        let name_path = Path::new(name);
        let c_name = CString::new(name.as_bytes()).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "installation path contains a NUL byte",
            )
        })?;
        if unsafe { mkdirat(current.as_raw_fd(), c_name.as_ptr(), 0o777) } != 0 {
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::AlreadyExists {
                return Err(InstallError::Io(error));
            }
        }
        // O_NOFOLLOW makes a symlink replacement fail instead of redirecting
        // the next directory or file operation outside the staging root.
        current = openat_owned(current.as_raw_fd(), name_path, directory_flags, 0)
            .map_err(|error| destination_io_error(error, parent))?;
    }
    Ok(current)
}

fn write_destination(
    destination: &Destination,
    contents: &[u8],
    source: Option<&Path>,
) -> Result<(), InstallError> {
    #[cfg(target_os = "linux")]
    {
        let root = open_destination_root(&destination.root, destination.root_identity)?;
        let parent = destination
            .relative
            .parent()
            .unwrap_or_else(|| Path::new(""));
        let parent = open_parent_directories(&root, parent)?;
        let name = destination
            .relative
            .file_name()
            .ok_or_else(|| InstallError::InvalidDestination(destination.path.clone()))?;
        let mut input = source.map(fs::File::open).transpose()?;
        let permissions = input
            .as_ref()
            .map(|file| file.metadata().map(|m| m.permissions()));
        let permissions = permissions.transpose()?;
        let mut output = openat_owned(
            parent.as_raw_fd(),
            Path::new(name),
            O_WRONLY | O_CREAT | O_TRUNC | O_NOFOLLOW | O_CLOEXEC,
            0o666,
        )
        .map_err(|error| destination_io_error(error, &destination.path))?;
        if let Some(input) = input.as_mut() {
            io::copy(input, &mut output)?;
            if let Some(permissions) = permissions {
                // File::set_permissions operates on the descriptor, so a
                // pathname swap cannot redirect the permission update.
                output.set_permissions(permissions)?;
            }
        } else {
            output.write_all(contents)?;
        }
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (destination, contents, source);
        Err(InstallError::Io(io::Error::new(
            io::ErrorKind::Unsupported,
            "descriptor-relative installation is only supported on Linux",
        )))
    }
}

fn write_file(
    options: &InstallOptions,
    relative: impl AsRef<Path>,
    contents: &[u8],
    trust: DestinationTrust,
) -> Result<(), InstallError> {
    let destination = destination_path(options, relative, trust)?;
    #[cfg(test)]
    run_destination_write_hook();
    write_destination(&destination, contents, None)
}

fn copy_executable(
    options: &InstallOptions,
    executable_dir: &Path,
    name: &str,
    trust: DestinationTrust,
) -> Result<(), InstallError> {
    let source = executable_dir.join(name);
    let destination = destination_path(
        options,
        Path::new("share/openbangla-keyboard").join(name),
        trust,
    )?;
    if source == destination.path {
        return Ok(());
    }
    #[cfg(test)]
    run_destination_write_hook();
    write_destination(&destination, &[], Some(&source))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let path = env::temp_dir().join(format!(
                "openbangla-install-race-{}-{}",
                std::process::id(),
                NEXT_DIR.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    struct HookGuard;

    impl Drop for HookGuard {
        fn drop(&mut self) {
            DESTINATION_WRITE_HOOK.with(|slot| *slot.borrow_mut() = None);
            DESTINATION_ROOT_OPEN_HOOK.with(|slot| *slot.borrow_mut() = None);
        }
    }

    #[test]
    fn write_rejects_untrusted_destdir_before_root_open() {
        use std::{cell::Cell, rc::Rc};

        let dir = TestDir::new();
        let destdir = dir.0.join("dest");
        let moved = dir.0.join("moved");
        let outside = dir.0.join("outside");
        fs::create_dir_all(&destdir).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let options = InstallOptions {
            prefix: PathBuf::from("/usr"),
            destdir: Some(destdir.clone()),
        };
        let _guard = HookGuard;
        let hook_ran = Rc::new(Cell::new(false));
        let hook_ran_clone = Rc::clone(&hook_ran);
        let hook_destdir = destdir.clone();
        let hook_moved = moved.clone();
        let hook_outside = outside.clone();
        DESTINATION_ROOT_OPEN_HOOK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || {
                hook_ran_clone.set(true);
                fs::rename(&hook_destdir, &hook_moved).unwrap();
                std::os::unix::fs::symlink(&hook_outside, &hook_destdir).unwrap();
            }));
        });

        let result = write_file(
            &options,
            "share/test.txt",
            b"must not escape",
            DestinationTrust::Untrusted,
        );

        assert!(matches!(result, Err(InstallError::UntrustedDestination(_))));
        assert!(!hook_ran.get(), "untrusted destination reached root open");
        assert!(!destdir.join("usr/share/test.txt").exists());
        assert!(!moved.join("usr/share/test.txt").exists());
        assert!(!outside.join("usr/share/test.txt").exists());
    }

    #[test]
    fn write_rejects_destdir_root_replaced_after_validation() {
        let dir = TestDir::new();
        let destdir = dir.0.join("dest");
        let outside = dir.0.join("outside");
        fs::create_dir_all(&destdir).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let options = InstallOptions {
            prefix: PathBuf::from("/usr"),
            destdir: Some(destdir.clone()),
        };
        let _guard = HookGuard;
        let hook_destdir = destdir.clone();
        let hook_outside = outside.clone();
        DESTINATION_WRITE_HOOK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || {
                fs::remove_dir_all(&hook_destdir).unwrap();
                std::os::unix::fs::symlink(&hook_outside, &hook_destdir).unwrap();
            }));
        });

        let result = write_file(
            &options,
            "share/test.txt",
            b"must not escape",
            DestinationTrust::Trusted,
        );

        assert!(result.is_err(), "replacement destdir root was followed");
        assert!(!outside.join("usr/share/test.txt").exists());
    }

    #[test]
    fn write_rejects_symlink_replaced_after_containment_check() {
        let dir = TestDir::new();
        let destdir = dir.0.join("dest");
        let outside = dir.0.join("outside");
        let share = destdir.join("usr/share");
        fs::create_dir_all(&share).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let options = InstallOptions {
            prefix: PathBuf::from("/usr"),
            destdir: Some(destdir),
        };
        let _guard = HookGuard;
        let hook_share = share.clone();
        let hook_outside = outside.clone();
        DESTINATION_WRITE_HOOK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || {
                fs::remove_dir_all(&hook_share).unwrap();
                std::os::unix::fs::symlink(&hook_outside, &hook_share).unwrap();
            }));
        });

        let result = write_file(
            &options,
            "share/test.txt",
            b"must not escape",
            DestinationTrust::Trusted,
        );

        assert!(result.is_err(), "symlink replacement was followed");
        assert!(!outside.join("test.txt").exists());
    }
}
