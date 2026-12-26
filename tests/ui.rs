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

use openbangla_keyboard::{
    layout::discover_layouts, run_gui, settings::Settings, ui::top_bar::reconcile_selected_layout,
    UiError,
};

static ENV_LOCK: Mutex<()> = Mutex::new(());
static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new(label: &str) -> Self {
        let path = env::temp_dir().join(format!(
            "openbangla-ui-{label}-{}-{}",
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

fn config_file(root: &Path) -> PathBuf {
    root.join("OpenBangla").join("Keyboard.conf")
}

fn write_layout(path: &Path, name: &str) {
    fs::write(
        path,
        format!(
            r#"{{"info":{{"type":"fixed","version":2,"layout":{{"name":"{name}","version":"1"}}}},"layout":{{"Key_a_Normal":"a"}}}}"#
        ),
    )
    .unwrap();
}

#[test]
fn gui_entry_point_has_the_approved_signature() {
    let entry_point: fn() -> Result<(), UiError> = run_gui;
    let _ = entry_point;
}

#[test]
fn settings_keys_and_window_positions_round_trip() {
    let _guard = env_lock();
    let dir = TestDir::new("settings");
    let _env = EnvRestore::new(&[
        ("XDG_CONFIG_HOME", Some(dir.path().to_str().unwrap())),
        ("HOME", Some(dir.path().to_str().unwrap())),
    ]);
    let settings = Settings {
        layout_name: "Probhat".to_owned(),
        layout_path: dir.path().join("Probhat.json"),
        top_bar_window_position: (12, 34),
        layout_viewer_window_position: (56, 78),
        enter_key_closes_prev_win: true,
        candidate_win_horizontal: false,
        update_check: false,
        show_cw_phonetic: false,
        include_english_prev_win: false,
        show_prev_win_fixed: false,
        auto_vowel_form_fixed: false,
        auto_chandra_pos_fixed: false,
        traditional_kar_fixed: true,
        old_reph: false,
        number_pad_fixed: false,
        ..Settings::default()
    };

    settings.save().unwrap();

    let loaded = Settings::load();
    assert_eq!(loaded, settings);
    let contents = fs::read_to_string(config_file(dir.path())).unwrap();
    for expected in [
        "EnterKeyClosesPrevWin=true",
        "Horizontal=false",
        "Phonetic=false",
        "IncludeEnglishPhonetic=false",
        "ShowPrevWin=false",
        "AutoVowelForm=false",
        "AutoChandraPos=false",
        "TraditionalKar=true",
        "OldReph=false",
        "NumberPad=false",
        "UpdateCheck=false",
        "TopBar=@Point(12 34)",
        "LayoutViewer=@Point(56 78)",
    ] {
        assert!(contents.contains(expected), "missing {expected}");
    }
}

#[test]
fn frontend_layout_discovery_prefers_user_layout() {
    let system = TestDir::new("system");
    let user = TestDir::new("user");
    write_layout(&system.path().join("same.json"), "Same layout");
    write_layout(&user.path().join("same.json"), "Same layout");

    let layouts = discover_layouts(system.path(), user.path()).unwrap();

    assert_eq!(layouts.len(), 1);
    assert_eq!(layouts[0].path, user.path().join("same.json"));
}

#[test]
fn same_name_layout_override_updates_the_saved_engine_path() {
    let _guard = env_lock();
    let dir = TestDir::new("layout-override");
    let system = dir.path().join("system");
    let user = dir.path().join("user");
    fs::create_dir_all(&system).unwrap();
    fs::create_dir_all(&user).unwrap();
    write_layout(&system.join("same.json"), "Same layout");
    write_layout(&user.join("same.json"), "Same layout");
    let layouts = discover_layouts(&system, &user).unwrap();
    let mut settings = Settings {
        layout_name: "Same layout".to_owned(),
        layout_path: system.join("same.json"),
        ..Settings::default()
    };
    let _env = EnvRestore::new(&[
        ("XDG_CONFIG_HOME", Some(dir.path().to_str().unwrap())),
        ("XDG_DATA_HOME", Some(dir.path().to_str().unwrap())),
        ("HOME", Some(dir.path().to_str().unwrap())),
    ]);

    assert!(reconcile_selected_layout(&mut settings, &layouts));
    assert_eq!(settings.layout_path, user.join("same.json"));
    let config = settings.to_riti_config().unwrap();
    assert_eq!(
        config.get_layout_file_path(),
        user.join("same.json").to_str().unwrap()
    );
}
