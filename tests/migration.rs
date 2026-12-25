use std::{
    env, fs,
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::Duration,
};

use openbangla_keyboard::{migration::migrate_legacy, settings::Settings};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new(label: &str) -> Self {
        let path = env::temp_dir().join(format!(
            "openbangla-migration-{label}-{}-{}",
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

fn make_legacy(home: &Path) -> PathBuf {
    let legacy = home.join(".OpenBangla-Keyboard");
    fs::create_dir_all(legacy.join("Layouts")).unwrap();
    fs::write(
        legacy.join("autocorrect.json"),
        "{\"autocorrect\":{\"a\":\"আ\"}}",
    )
    .unwrap();
    fs::write(
        legacy.join("phonetic-candidate-selection.json"),
        "{\"selection\":\"a\"}",
    )
    .unwrap();
    fs::write(
        legacy.join("Layouts").join("old.json"),
        r#"{
  "info": {"layout": {"name": "Legacy", "version": "1", "developer": {"name": "Dev"}}},
  "layout": {"Key_A_Normal": "a"}
}"#,
    )
    .unwrap();
    legacy
}

#[test]
fn migrates_legacy_files_and_converts_old_layouts() {
    let dir = TestDir::new("success");
    let home = dir.path().join("home");
    let user = dir.path().join("user");
    fs::create_dir_all(&home).unwrap();
    let legacy = make_legacy(&home);
    let mut settings = Settings::default();

    let report = migrate_legacy(&home, &user, &mut settings).unwrap();

    assert_eq!(
        fs::read_to_string(user.join("autocorrect.json")).unwrap(),
        "{\"autocorrect\":{\"a\":\"আ\"}}"
    );
    assert_eq!(
        fs::read_to_string(user.join("phonetic-candidate-selection.json")).unwrap(),
        "{\"selection\":\"a\"}"
    );
    let converted = fs::read_to_string(user.join("layouts").join("old.json")).unwrap();
    assert!(converted.contains("Key_a_Normal"));
    assert!(legacy.is_dir());
    assert!(legacy.join("autocorrect.json").is_file());
    assert!(!settings.previous_user_data_remains);
    assert_eq!(report.copied_files.len(), 2);
    assert_eq!(report.converted_layouts.len(), 1);
    assert!(!report.legacy_dir_removed);
}

#[test]
fn migration_preserves_unhandled_entries_without_blocking_valid_files() {
    let dir = TestDir::new("unhandled");
    let home = dir.path().join("home");
    let user = dir.path().join("user");
    fs::create_dir_all(&home).unwrap();
    let legacy = make_legacy(&home);
    let nested = legacy.join("Layouts").join("Nested");
    fs::create_dir_all(&nested).unwrap();
    fs::write(nested.join("extra.json"), "nested layout").unwrap();
    fs::write(legacy.join("Layouts").join("import.avrolayout"), "avro").unwrap();
    fs::write(legacy.join("other.txt"), "keep me").unwrap();
    let mut settings = Settings::default();

    let report = migrate_legacy(&home, &user, &mut settings).unwrap();

    assert!(user.join("autocorrect.json").is_file());
    assert!(user.join("phonetic-candidate-selection.json").is_file());
    assert!(user.join("layouts").join("old.json").is_file());
    assert!(legacy
        .join("Layouts")
        .join("Nested")
        .join("extra.json")
        .is_file());
    assert!(legacy.join("Layouts").join("import.avrolayout").is_file());
    assert!(legacy.join("other.txt").is_file());
    assert!(settings.previous_user_data_remains);
    assert!(!report.legacy_dir_removed);
}

#[test]
fn migration_preserves_entries_created_after_initial_scan() {
    let dir = TestDir::new("late-entry");
    let home = dir.path().join("home");
    let user = dir.path().join("user");
    fs::create_dir_all(&home).unwrap();
    let legacy = make_legacy(&home);
    let late_path = legacy.join("late-entry.txt");
    let writer_legacy = legacy.clone();
    let destination = user.join("autocorrect.json");
    let writer = thread::spawn(move || {
        // Wait for the destination copy so the late entry is created while
        // migration is still running.
        for _ in 0..2_000 {
            if destination.exists() || !writer_legacy.exists() {
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }
        fs::write(writer_legacy.join("late-entry.txt"), "late").unwrap();
    });
    let mut settings = Settings::default();

    let result = migrate_legacy(&home, &user, &mut settings);
    writer.join().unwrap();
    let report = result.unwrap();

    assert!(late_path.is_file());
    assert!(legacy.join("Layouts").join("old.json").is_file());
    assert!(!report.legacy_dir_removed);
}

#[test]
fn migration_preserves_source_on_error() {
    let dir = TestDir::new("failure");
    let home = dir.path().join("home");
    let user = dir.path().join("user");
    fs::create_dir_all(&home).unwrap();
    let legacy = make_legacy(&home);
    fs::write(legacy.join("Layouts").join("old.json"), "{broken").unwrap();
    let mut settings = Settings::default();

    let result = migrate_legacy(&home, &user, &mut settings);

    assert!(result.is_err());
    assert!(legacy.is_dir());
    assert!(legacy.join("autocorrect.json").is_file());
    assert!(legacy.join("Layouts").join("old.json").is_file());
    assert!(settings.previous_user_data_remains);
}
