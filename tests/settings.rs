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
    let contents = fs::read_to_string(file).unwrap();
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
        Paths::user_data_dir().join("autocorrect.json")
    );
}
