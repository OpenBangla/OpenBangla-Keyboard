use std::{env, fs, io, path::PathBuf};

/// Filesystem locations used by OpenBangla Keyboard.
pub struct Paths;

impl Paths {
    /// The read-only data directory used by the existing Linux installation.
    pub fn system_data_dir() -> PathBuf {
        PathBuf::from("/usr/share/openbangla-keyboard")
    }

    /// The per-user data directory, following the XDG base directory rules.
    pub fn user_data_dir() -> PathBuf {
        let base = env::var_os("XDG_DATA_HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                env::var_os("HOME")
                    .filter(|value| !value.is_empty())
                    .map(|home| PathBuf::from(home).join(".local/share"))
            })
            .unwrap_or_else(|| PathBuf::from(".local/share"));

        base.join("openbangla-keyboard")
    }

    /// Create the user data directory and its layouts subdirectory.
    pub fn ensure_user_dirs() -> io::Result<()> {
        fs::create_dir_all(Self::user_data_dir().join("layouts"))
    }
}
