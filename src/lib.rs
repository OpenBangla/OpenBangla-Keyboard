pub mod conversion;
pub mod engine;
pub mod ibus;
pub mod install;
pub mod layout;
pub mod migration;
pub mod paths;
pub mod settings;
pub mod ui;

pub use engine::{Engine, KeyAction};
pub use ibus::{map_key, map_modifiers, run_ibus_engine, IbusError, Modifiers};
pub use install::{
    install, install_trusted, install_trusted_with_executable_dir, install_with_executable_dir,
    InstallError, InstallOptions,
};

pub use conversion::{convert_avro_v5, convert_layout_format, ConversionError};
pub use layout::{discover_layouts, LayoutDesc, LayoutType};
pub use migration::{migrate_legacy, MigrationError, MigrationReport};
pub use ui::{run_gui, UiError};
