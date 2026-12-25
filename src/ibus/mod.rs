mod ffi;
pub mod keycode;

use std::{env, ffi::OsStr, fmt};

use crate::settings::{ConfigError, Settings};

pub use keycode::{map_key, map_modifiers, Modifiers};

/// An error encountered while starting the iBus engine.
#[derive(Debug)]
pub enum IbusError {
    Config(ConfigError),
    Ffi(String),
}

impl fmt::Display for IbusError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(error) => write!(formatter, "{error}"),
            Self::Ffi(message) => write!(formatter, "iBus error: {message}"),
        }
    }
}

impl std::error::Error for IbusError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Config(error) => Some(error),
            Self::Ffi(_) => None,
        }
    }
}

impl From<ConfigError> for IbusError {
    fn from(error: ConfigError) -> Self {
        Self::Config(error)
    }
}

/// Run the Rust input engine on the iBus main loop.
///
/// The first argument `--ibus` selects the legacy daemon-launched mode, which
/// requests the OpenBangla bus name instead of registering a component.
pub fn run_ibus_engine() -> Result<(), IbusError> {
    let settings = Settings::load();
    let config = settings.to_riti_config()?;
    let ibus_mode = env::args_os().nth(1).as_deref() == Some(OsStr::new("--ibus"));
    ffi::run(config, settings, ibus_mode)
}
