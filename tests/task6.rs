use std::{
    fs,
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicUsize, Ordering},
};

use openbangla_keyboard::{
    settings::Settings,
    ui::{
        autocorrect_dialog::{load_entries, read_entries, save_user_entries, update_entry},
        layout_import::import_avro_layout,
        single_instance::{acquire_at, Acquisition},
        top_bar::migrate_legacy_at_startup,
        updater::{
            evaluate_update, is_update_available, parse_update_info, UpdateCheck, UPDATE_URL,
        },
    },
};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "openbangla-task6-{label}-{}-{}",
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

#[test]
fn avro_import_uses_the_user_layout_directory() {
    let dir = TestDir::new("import");
    let input = dir.path().join("example.avrolayout");
    fs::write(
        &input,
        "<AvroKeyboard><AvroKeyboardVersion>5</AvroKeyboardVersion><LayoutName>Example</LayoutName><LayoutVersion>1</LayoutVersion><Key_a_Normal>a</Key_a_Normal></AvroKeyboard>",
    )
    .unwrap();
    let user = dir.path().join("user");

    let output = import_avro_layout(&input, &user).unwrap();

    assert_eq!(output, user.join("layouts").join("example.json"));
    let contents = fs::read_to_string(output).unwrap();
    assert!(contents.contains("Example"));
    assert!(contents.contains("Key_a_Normal"));
}

#[test]
fn autocorrect_user_entries_override_system_entries_and_round_trip() {
    let dir = TestDir::new("autocorrect");
    let system = dir.path().join("system.json");
    let user = dir.path().join("user.json");
    fs::write(&system, r#"{"a":"system","b":"bee"}"#).unwrap();
    fs::write(&user, r#"{"a":"user"}"#).unwrap();

    let mut entries = load_entries(&system, &user).unwrap();
    let merged = entries.merged();
    assert_eq!(merged.get("a").map(String::as_str), Some("user"));
    assert_eq!(merged.get("b").map(String::as_str), Some("bee"));

    assert!(update_entry(&mut entries.user, " c ", " see "));
    assert!(!update_entry(&mut entries.user, "", "empty"));
    save_user_entries(&user, &entries.user).unwrap();

    let saved = read_entries(&user).unwrap();
    assert_eq!(saved.get("c").map(String::as_str), Some("see"));
    assert_eq!(saved.get("a").map(String::as_str), Some("user"));
}

#[test]
fn update_metadata_and_version_comparison_match_the_legacy_format() {
    assert_eq!(
        UPDATE_URL,
        "https://raw.githubusercontent.com/OpenBangla/OpenBangla-Keyboard/master/UPDATES.json"
    );
    let json = r#"{"updates":{"linux":{"open-url":"https://example.test/open","latest-version":"2.1.0","download-url":"https://example.test/download","changelog":"https://example.test/changes"}}}"#;
    let info = parse_update_info(json).unwrap();
    assert_eq!(info.latest_version, "2.1.0");
    assert_eq!(info.open_url, "https://example.test/open");
    assert!(is_update_available("2.1.0", "2.0.0"));
    assert!(!is_update_available("2.0.0", "2.0.0"));
    assert!(matches!(
        evaluate_update(json, "2.0.0").unwrap(),
        UpdateCheck::UpdateAvailable(_)
    ));
}

#[test]
fn a_second_instance_is_detected_without_removing_the_first_socket() {
    let dir = TestDir::new("instance");
    let name = format!("openbangla-task6-{}", process::id());
    let first = acquire_at(&name, dir.path()).unwrap();
    let guard = match first {
        Acquisition::Acquired(guard) => guard,
        Acquisition::AlreadyRunning => panic!("first acquisition was rejected"),
    };

    assert!(matches!(
        acquire_at(&name, dir.path()).unwrap(),
        Acquisition::AlreadyRunning
    ));
    drop(guard);

    let third = acquire_at(&name, dir.path()).unwrap();
    assert!(matches!(third, Acquisition::Acquired(_)));
}

#[test]
fn startup_migration_is_conditional_on_the_legacy_flag() {
    let dir = TestDir::new("migration");
    let home = dir.path().join("home");
    let user = dir.path().join("user");
    let legacy = home.join(".OpenBangla-Keyboard");
    fs::create_dir_all(&legacy).unwrap();
    fs::write(legacy.join("autocorrect.json"), r#"{"a":"আ"}"#).unwrap();
    let mut settings = Settings {
        previous_user_data_remains: false,
        ..Settings::default()
    };

    assert!(!migrate_legacy_at_startup(&mut settings, &home, &user).unwrap());
    assert!(!user.join("autocorrect.json").exists());

    // An invalid legacy path would fail if migration were called while the
    // completion flag is false.
    fs::remove_dir_all(&legacy).unwrap();
    fs::write(&legacy, "not a directory").unwrap();
    assert!(!migrate_legacy_at_startup(&mut settings, &home, &user).unwrap());
    fs::remove_file(&legacy).unwrap();
    fs::create_dir_all(&legacy).unwrap();
    fs::write(legacy.join("autocorrect.json"), r#"{"a":"আ"}"#).unwrap();

    settings.previous_user_data_remains = true;
    assert!(migrate_legacy_at_startup(&mut settings, &home, &user).unwrap());
    assert!(user.join("autocorrect.json").is_file());
    assert!(!settings.previous_user_data_remains);
}

#[test]
fn autocorrect_json_must_remain_a_flat_string_map() {
    let dir = TestDir::new("autocorrect-invalid");
    let path = dir.path().join("autocorrect.json");
    fs::write(&path, r#"{"nested":{"a":"b"}}"#).unwrap();

    assert!(read_entries(&path).is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), r#"{"nested":{"a":"b"}}"#);
}
