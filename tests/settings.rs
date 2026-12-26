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

use openbangla_keyboard::{paths::Paths, settings::Settings};

static ENV_LOCK: Mutex<()> = Mutex::new(());
static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new(label: &str) -> Self {
        let path = env::temp_dir().join(format!(
            "openbangla-settings-{label}-{}-{}",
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

fn running_as_root() -> bool {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        fs::metadata("/proc/self")
            .map(|metadata| metadata.uid() == 0)
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

#[cfg(target_os = "linux")]
extern "C" {
    fn umask(mask: u32) -> u32;
}

#[cfg(target_os = "linux")]
struct UmaskGuard(u32);

#[cfg(target_os = "linux")]
impl UmaskGuard {
    fn new(mask: u32) -> Self {
        Self(unsafe { umask(mask) })
    }
}

#[cfg(target_os = "linux")]
impl Drop for UmaskGuard {
    fn drop(&mut self) {
        unsafe {
            umask(self.0);
        }
    }
}

#[test]
fn defaults_match_the_legacy_layout_and_options() {
    let _guard = env_lock();
    let dir = TestDir::new("defaults");
    let _env = EnvRestore::new(&[
        ("XDG_CONFIG_HOME", Some(dir.path().to_str().unwrap())),
        ("HOME", Some(dir.path().to_str().unwrap())),
    ]);

    let settings = Settings::load();

    assert_eq!(settings.layout_name, "Avro Phonetic");
    assert_eq!(
        settings.layout_path,
        PathBuf::from("/usr/share/openbangla-keyboard/layouts/avrophonetic.json")
    );
    assert!(!settings.enter_key_closes_prev_win);
    assert!(settings.show_prev_win_fixed);
    assert!(settings.auto_vowel_form_fixed);
    assert!(settings.auto_chandra_pos_fixed);
    assert!(!settings.traditional_kar_fixed);
    assert!(settings.number_pad_fixed);
    assert!(settings.old_reph);
    assert!(settings.candidate_win_horizontal);
    assert!(settings.show_cw_phonetic);
    assert!(settings.update_check);
    assert!(settings.include_english_prev_win);
    assert!(settings.previous_user_data_remains);
}

#[test]
fn loads_existing_qsettings_keys() {
    let _guard = env_lock();
    let dir = TestDir::new("load");
    let _env = EnvRestore::new(&[("XDG_CONFIG_HOME", Some(dir.path().to_str().unwrap()))]);
    let file = config_file(dir.path());
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(
        file,
        "[layout]\n\
         name=Probhat\n\
         path=/tmp/Probhat.json\n\n\
         [settings]\n\
         EnterKeyClosesPrevWin=true\n\
         UpdateCheck=false\n\
         PreviousUserDataRemains=false\n\n\
         [settings/FixedLayout]\n\
         ShowPrevWin=false\n\
         AutoVowelForm=false\n\
         AutoChandraPos=false\n\
         TraditionalKar=true\n\
         NumberPad=false\n\
         OldReph=false\n\n\
         [settings/CandidateWin]\n\
         Horizontal=false\n\
         Phonetic=false\n\n\
         [settings/PreviewWin]\n\
         IncludeEnglishPhonetic=false\n\n\
         [window/positions]\n\
         TopBar=@Point(12 34)\n\
         LayoutViewer=@Point(56 78)\n",
    )
    .unwrap();

    let settings = Settings::load();

    assert_eq!(settings.layout_name, "Probhat");
    assert_eq!(settings.layout_path, PathBuf::from("/tmp/Probhat.json"));
    assert!(settings.enter_key_closes_prev_win);
    assert!(!settings.update_check);
    assert!(!settings.previous_user_data_remains);
    assert!(!settings.show_prev_win_fixed);
    assert!(!settings.auto_vowel_form_fixed);
    assert!(!settings.auto_chandra_pos_fixed);
    assert!(settings.traditional_kar_fixed);
    assert!(!settings.number_pad_fixed);
    assert!(!settings.old_reph);
    assert!(!settings.candidate_win_horizontal);
    assert!(!settings.show_cw_phonetic);
    assert!(!settings.include_english_prev_win);
    assert_eq!(settings.top_bar_window_position, (12, 34));
    assert_eq!(settings.layout_viewer_window_position, (56, 78));
}

#[test]
fn save_round_trips_qsettings_keys() {
    let _guard = env_lock();
    let dir = TestDir::new("save");
    let _env = EnvRestore::new(&[("XDG_CONFIG_HOME", Some(dir.path().to_str().unwrap()))]);
    let mut settings = Settings::load();
    settings.layout_name = "Probhat".to_owned();
    settings.layout_path = PathBuf::from("/tmp/Probhat.json");
    settings.show_prev_win_fixed = false;
    settings.traditional_kar_fixed = true;
    settings.top_bar_window_position = (12, 34);

    settings.save().unwrap();

    let file = config_file(dir.path());
    let contents = fs::read_to_string(&file).unwrap();
    assert!(contents.contains("[layout]"));
    assert!(contents.contains("name=Probhat"));
    assert!(contents.contains("path=/tmp/Probhat.json"));
    assert!(contents.contains("ShowPrevWin=false"));
    assert!(contents.contains("TraditionalKar=true"));
    assert!(contents.contains("TopBar=@Point(12 34)"));

    let loaded = Settings::load();
    assert_eq!(loaded.layout_name, settings.layout_name);
    assert_eq!(loaded.layout_path, settings.layout_path);
    assert_eq!(loaded.show_prev_win_fixed, false);
    assert_eq!(loaded.traditional_kar_fixed, true);
    assert_eq!(loaded.top_bar_window_position, (12, 34));
}

#[test]
fn riti_config_uses_the_current_riti_api_and_legacy_options() {
    let _guard = env_lock();
    let dir = TestDir::new("riti");
    let xdg_data = dir.path().join("data");
    let _env = EnvRestore::new(&[
        ("XDG_CONFIG_HOME", Some(dir.path().to_str().unwrap())),
        ("XDG_DATA_HOME", Some(xdg_data.to_str().unwrap())),
        ("HOME", Some(dir.path().to_str().unwrap())),
    ]);
    let mut settings = Settings::load();
    settings.show_cw_phonetic = false;
    settings.include_english_prev_win = false;
    settings.show_prev_win_fixed = false;
    settings.auto_vowel_form_fixed = false;
    settings.auto_chandra_pos_fixed = false;
    settings.traditional_kar_fixed = true;
    settings.number_pad_fixed = false;
    settings.old_reph = false;

    let config: riti::config::Config = settings.to_riti_config().unwrap();

    assert_eq!(config.get_layout_file_path(), "avro_phonetic");
    assert!(!config.get_phonetic_suggestion());
    assert!(!config.get_suggestion_include_english());
    assert!(!config.get_fixed_suggestion());
    assert!(!config.get_fixed_automatic_vowel());
    assert!(!config.get_fixed_automatic_chandra());
    assert!(config.get_fixed_traditional_kar());
    assert!(!config.get_fixed_numpad());
    assert!(!config.get_fixed_old_reph());
    assert_eq!(
        config.get_user_phonetic_autocorrect(),
        Paths::user_data_dir().unwrap().join("autocorrect.json")
    );
}

#[test]
fn qt5_fixture_loads_escaped_values_and_nested_keys() {
    let _guard = env_lock();
    let dir = TestDir::new("qt5-load");
    let _env = EnvRestore::new(&[("XDG_CONFIG_HOME", Some(dir.path().to_str().unwrap()))]);
    let file = config_file(dir.path());
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, include_str!("fixtures/qt5-qsettings.conf")).unwrap();

    let settings = Settings::load();

    assert_eq!(settings.layout_name, "Avro Phonetic");
    assert_eq!(
        settings.layout_path,
        PathBuf::from("/tmp/বাংলা;with,comma=equals.json")
    );
    assert_eq!(settings.top_bar_window_position, (12, 34));
    assert_eq!(settings.layout_viewer_window_position, (56, 78));
}

#[test]
fn save_uses_qt5_string_escaping() {
    let _guard = env_lock();
    let dir = TestDir::new("qt5-save");
    let _env = EnvRestore::new(&[("XDG_CONFIG_HOME", Some(dir.path().to_str().unwrap()))]);
    let mut settings = Settings::load();
    settings.layout_name = "বাংলা ; , = \" \\ \n".to_owned();
    settings.layout_path = PathBuf::from("/tmp/বাংলা;with,comma=equals.json");

    settings.save().unwrap();

    let file = config_file(dir.path());
    let contents = fs::read_to_string(&file).unwrap();
    assert!(contents.contains(r#"name="\x9ac\x9be\x982\x9b2\x9be ; , = \" \\ \n""#));
    assert!(contents.contains(r#"path="/tmp/\x9ac\x9be\x982\x9b2\x9be;with,comma=equals.json""#));

    settings.layout_name = "\0\u{1}A\u{7}\u{8}\u{c}\n\r\t\u{b}".to_owned();
    settings.save().unwrap();
    let contents = fs::read_to_string(&file).unwrap();
    assert!(contents.contains(r#"name=@String(\0\x1\x41\a\b\f\n\r\t\v)"#));
}

#[test]
fn save_preserves_unknown_qsettings_entries() {
    let _guard = env_lock();
    let dir = TestDir::new("unknown");
    let _env = EnvRestore::new(&[("XDG_CONFIG_HOME", Some(dir.path().to_str().unwrap()))]);
    let file = config_file(dir.path());
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, include_str!("fixtures/qt5-qsettings.conf")).unwrap();
    let settings = Settings::load();

    settings.save().unwrap();

    let contents = fs::read_to_string(&file).unwrap();
    assert!(contents.contains(r#"at=@@starts"#));
    assert!(contents.contains(r#"controls=@String(\0\x1\x41\a\b\f\n\r\t\v)"#));
    assert!(contents.contains(r#"equals="a=b;c,d""#));
    assert!(contents.contains("key%20%3B%2C%3D%25%20%U09AC%U09BE%U0982%U09B2%U09BE=key value"));
    assert!(contents.contains(r#"list=one, "two,with,commas", \x9ac\x9be\x982\x9b2\x9be"#));
    assert!(contents.contains(r#"unicode="\x9ac\x9be\x982\x9b2\x9be ; , = \" \\ \n""#));
}

#[test]
fn custom_avro_name_uses_the_saved_layout_path() {
    let _guard = env_lock();
    let dir = TestDir::new("custom-avro");
    let xdg_data = dir.path().join("data");
    let _env = EnvRestore::new(&[
        ("XDG_CONFIG_HOME", Some(dir.path().to_str().unwrap())),
        ("XDG_DATA_HOME", Some(xdg_data.to_str().unwrap())),
        ("HOME", Some(dir.path().to_str().unwrap())),
    ]);
    let layout = dir.path().join("custom-avro.json");
    fs::write(&layout, "{}\n").unwrap();
    let file = config_file(dir.path());
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(
        file,
        format!(
            "[layout]\nname=Avro Phonetic\npath={}\n",
            layout.to_str().unwrap()
        ),
    )
    .unwrap();

    let settings = Settings::load();
    let config = settings.to_riti_config().unwrap();

    assert_eq!(config.get_layout_file_path(), layout.to_str().unwrap());
}

#[test]
fn failed_atomic_save_preserves_the_existing_file() {
    if running_as_root() {
        return;
    }
    let _guard = env_lock();
    let dir = TestDir::new("atomic");
    let _env = EnvRestore::new(&[("XDG_CONFIG_HOME", Some(dir.path().to_str().unwrap()))]);
    let file = config_file(dir.path());
    let parent = file.parent().unwrap();
    fs::create_dir_all(parent).unwrap();
    let original = "[layout]\nname=Original\n";
    fs::write(&file, original).unwrap();
    let mut settings = Settings::load();
    settings.layout_name = "Changed".to_owned();

    let mut permissions = fs::metadata(parent).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(parent, permissions).unwrap();
    let result = settings.save();
    let mut permissions = fs::metadata(parent).unwrap().permissions();
    permissions.set_readonly(false);
    fs::set_permissions(parent, permissions).unwrap();

    assert!(result.is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), original);
}

#[test]
fn inline_and_full_line_comments_are_discarded_but_quoted_semicolons_survive() {
    let _guard = env_lock();
    let dir = TestDir::new("inline-comments");
    let _env = EnvRestore::new(&[("XDG_CONFIG_HOME", Some(dir.path().to_str().unwrap()))]);
    let file = config_file(dir.path());
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(
        &file,
        "# full-line comment\n[layout]\nname=Avro Phonetic ; comment\npath=\"/tmp/layout;with,comma=equals.json\" ; another comment\n",
    )
    .unwrap();

    let settings = Settings::load();
    assert_eq!(settings.layout_name, "Avro Phonetic");
    assert_eq!(
        settings.layout_path,
        PathBuf::from("/tmp/layout;with,comma=equals.json")
    );

    settings.save().unwrap();
    let contents = fs::read_to_string(&file).unwrap();
    assert!(!contents.contains("comment"));
    assert!(contents.contains("path=\"/tmp/layout;with,comma=equals.json\""));
}

#[test]
fn save_rejects_a_relative_config_home_without_a_home_fallback() {
    let _guard = env_lock();
    let _env = EnvRestore::new(&[("XDG_CONFIG_HOME", Some("relative-config")), ("HOME", None)]);
    let settings = Settings::default();

    assert!(settings.save().is_err());
}

#[test]
fn atomic_save_preserves_existing_file_permissions() {
    let _guard = env_lock();
    #[cfg(target_os = "linux")]
    let _umask = UmaskGuard::new(0o022);
    let dir = TestDir::new("permissions");
    let _env = EnvRestore::new(&[("XDG_CONFIG_HOME", Some(dir.path().to_str().unwrap()))]);
    let file = config_file(dir.path());
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "[layout]\nname=Original\n").unwrap();

    use std::os::unix::fs::PermissionsExt;
    let mut permissions = fs::metadata(&file).unwrap().permissions();
    permissions.set_mode(0o600);
    fs::set_permissions(&file, permissions).unwrap();
    let mut settings = Settings::load();
    settings.layout_name = "Changed".to_owned();

    settings.save().unwrap();

    let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}
