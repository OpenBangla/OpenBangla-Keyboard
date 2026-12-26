use std::{
    env,
    ffi::OsString,
    fs,
    path::PathBuf,
    process,
    sync::atomic::{AtomicUsize, Ordering},
};

use openbangla_keyboard::{run_ibus_engine, settings::ConfigError, IbusError};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let path = env::temp_dir().join(format!(
            "openbangla-ibus-{}-{}",
            process::id(),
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

struct EnvRestore(Vec<(&'static str, Option<OsString>)>);

impl EnvRestore {
    fn new(vars: &[(&'static str, Option<&str>)]) -> Self {
        let previous = vars
            .iter()
            .map(|(key, _)| (*key, env::var_os(key)))
            .collect();
        for (key, value) in vars {
            match value {
                Some(value) => env::set_var(key, value),
                None => env::remove_var(key),
            }
        }
        Self(previous)
    }
}

impl Drop for EnvRestore {
    fn drop(&mut self) {
        for (key, value) in self.0.drain(..) {
            match value {
                Some(value) => env::set_var(key, value),
                None => env::remove_var(key),
            }
        }
    }
}

#[test]
fn ibus_entry_point_has_the_approved_signature() {
    let _entry_point: fn() -> Result<(), IbusError> = run_ibus_engine;
}

#[test]
fn startup_rejects_a_missing_layout_before_entering_ibus() {
    let dir = TestDir::new();
    let _env = EnvRestore::new(&[
        ("XDG_CONFIG_HOME", Some(dir.0.to_str().unwrap())),
        ("XDG_DATA_HOME", Some(dir.0.join("data").to_str().unwrap())),
    ]);
    let missing = dir.0.join("missing-layout.json");
    let config = dir.0.join("OpenBangla").join("Keyboard.conf");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(
        config,
        format!("[layout]\nname=Missing\npath={}\n", missing.display()),
    )
    .unwrap();

    match run_ibus_engine() {
        Err(IbusError::Config(ConfigError::InvalidLayout(layout))) => {
            assert_eq!(layout, missing.to_string_lossy());
        }
        other => panic!("expected a layout configuration error, got {other:?}"),
    }
}
