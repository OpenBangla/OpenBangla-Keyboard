use std::{
    env,
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

const DEFAULT_SYSTEM_DATA_DIR: &str = "/usr/share/openbangla-keyboard";

/// Quote one argument for the shell-like command lines used by iBus.
pub(crate) fn quote_command_argument(value: &str) -> String {
    if !value.chars().any(is_shell_reserved) {
        return value.to_owned();
    }

    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('"');
    for c in value.chars() {
        match c {
            '\\' => quoted.push_str("\\\\"),
            '"' => quoted.push_str("\\\""),
            '$' => quoted.push_str("\\$"),
            '`' => quoted.push_str("\\`"),
            _ => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

fn is_shell_reserved(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '&' | '<'
                | '>'
                | '|'
                | ';'
                | '*'
                | '?'
                | '#'
                | '('
                | ')'
                | '~'
                | '\''
                | '!'
                | '['
                | ']'
                | '"'
                | '\\'
                | '$'
                | '`'
        )
}

fn is_application_executable(executable: &Path) -> bool {
    matches!(
        executable.file_name().and_then(OsStr::to_str),
        Some("ibus-openbangla") | Some("openbangla-gui")
    )
}

/// Filesystem locations used by OpenBangla Keyboard.
pub struct Paths;

impl Paths {
    /// The read-only data directory used by the installed Linux application.
    ///
    /// The companion installer places the applications in
    /// `<prefix>/share/openbangla-keyboard`, while Cargo may place them in
    /// `<prefix>/bin`. Both locations recover a non-default prefix; unrelated
    /// test executables retain the traditional `/usr` fallback.
    pub fn system_data_dir() -> PathBuf {
        match env::current_exe() {
            Ok(executable) => Self::system_data_dir_for_executable(&executable),
            Err(_) => Self::default_system_data_dir(),
        }
    }

    /// Resolve the data directory for an installed application executable.
    ///
    /// This pure form is also useful to callers that need to test a custom
    /// prefix without replacing their running test executable.
    pub fn system_data_dir_for_executable(executable: &Path) -> PathBuf {
        if let Some(data_dir) = executable.parent() {
            let is_data_dir = data_dir.file_name() == Some(OsStr::new("openbangla-keyboard"));
            let is_share_dir = data_dir.parent().and_then(|parent| parent.file_name())
                == Some(OsStr::new("share"));
            if is_data_dir && is_share_dir {
                return data_dir.to_path_buf();
            }
        }

        if is_application_executable(executable) {
            if let Some(bin_dir) = executable.parent() {
                if bin_dir.file_name() == Some(OsStr::new("bin")) {
                    if let Some(prefix) = bin_dir.parent() {
                        return prefix.join("share/openbangla-keyboard");
                    }
                }
            }
        }
        Self::default_system_data_dir()
    }

    fn default_system_data_dir() -> PathBuf {
        PathBuf::from(DEFAULT_SYSTEM_DATA_DIR)
    }

    /// The per-user data directory, following the XDG base directory rules.
    ///
    /// Relative XDG values are ignored. If neither an absolute XDG data home
    /// nor an absolute home directory is available, return an error instead of
    /// redirecting files into the process working directory.
    pub fn user_data_dir() -> io::Result<PathBuf> {
        let base = env::var_os("XDG_DATA_HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| {
                env::var_os("HOME")
                    .filter(|value| !value.is_empty())
                    .map(PathBuf::from)
                    .filter(|home| home.is_absolute())
                    .map(|home| home.join(".local/share"))
            })
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "no absolute XDG_DATA_HOME or HOME directory is available",
                )
            })?;

        Ok(base.join("openbangla-keyboard"))
    }

    /// Create the user data directory and its layouts subdirectory.
    pub fn ensure_user_dirs() -> io::Result<()> {
        fs::create_dir_all(Self::user_data_dir()?.join("layouts"))
    }
}
