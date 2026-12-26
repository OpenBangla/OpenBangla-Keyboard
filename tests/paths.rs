use std::{
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex, MutexGuard,
    },
};

use openbangla_keyboard::paths::Paths;

static ENV_LOCK: Mutex<()> = Mutex::new(());
static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new(label: &str) -> Self {
        let path = env::temp_dir().join(format!(
            "openbangla-paths-{label}-{}-{}",
            process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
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

fn env_lock() -> MutexGuard<'static, ()> {
    ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner())
}

#[test]
fn system_data_dir_uses_the_existing_install_location() {
    assert_eq!(
        Paths::system_data_dir(),
        PathBuf::from("/usr/share/openbangla-keyboard")
    );
}

#[test]
fn system_data_dir_follows_a_custom_installed_prefix() {
    for name in ["ibus-openbangla", "openbangla-gui"] {
        let executable = Path::new("/opt/custom/share/openbangla-keyboard").join(name);

        assert_eq!(
            Paths::system_data_dir_for_executable(&executable),
            PathBuf::from("/opt/custom/share/openbangla-keyboard")
        );
    }
}

#[test]
fn system_data_dir_follows_a_custom_bin_prefix() {
    for name in ["ibus-openbangla", "openbangla-gui"] {
        let executable = Path::new("/opt/custom/bin").join(name);

        assert_eq!(
            Paths::system_data_dir_for_executable(&executable),
            PathBuf::from("/opt/custom/share/openbangla-keyboard")
        );
    }
}

#[test]
fn user_data_dir_honors_xdg_data_home() {
    let _guard = env_lock();
    let dir = TestDir::new("xdg");
    let xdg = dir.path().join("data");
    let _env = EnvRestore::new(&[
        ("XDG_DATA_HOME", Some(xdg.to_str().unwrap())),
        ("HOME", Some("/home/ignored")),
    ]);

    assert_eq!(
        Paths::user_data_dir().unwrap(),
        xdg.join("openbangla-keyboard")
    );
}

#[test]
fn user_data_dir_falls_back_to_home() {
    let _guard = env_lock();
    let _env = EnvRestore::new(&[("XDG_DATA_HOME", None), ("HOME", Some("/home/example"))]);

    assert_eq!(
        Paths::user_data_dir().unwrap(),
        PathBuf::from("/home/example/.local/share/openbangla-keyboard")
    );
}

#[test]
fn relative_xdg_data_home_falls_back_to_an_absolute_home() {
    let _guard = env_lock();
    let _env = EnvRestore::new(&[
        ("XDG_DATA_HOME", Some("relative-data")),
        ("HOME", Some("/home/example")),
    ]);

    assert_eq!(
        Paths::user_data_dir().unwrap(),
        PathBuf::from("/home/example/.local/share/openbangla-keyboard")
    );
}

#[test]
fn missing_absolute_home_and_xdg_data_home_are_an_error() {
    let _guard = env_lock();
    let _env = EnvRestore::new(&[("XDG_DATA_HOME", Some("relative-data")), ("HOME", None)]);

    assert!(Paths::user_data_dir().is_err());
    assert!(Paths::ensure_user_dirs().is_err());
}

#[test]
fn ensure_user_dirs_creates_data_and_layout_directories() {
    let _guard = env_lock();
    let dir = TestDir::new("dirs");
    let xdg = dir.path().join("data");
    let _env = EnvRestore::new(&[("XDG_DATA_HOME", Some(xdg.to_str().unwrap()))]);

    Paths::ensure_user_dirs().unwrap();

    assert!(Paths::user_data_dir().unwrap().is_dir());
    assert!(Paths::user_data_dir().unwrap().join("layouts").is_dir());
}
