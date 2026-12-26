use std::{
    cell::Cell,
    fs,
    io::{Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

use openbangla_keyboard::{
    migration::{migrate_legacy, MigrationReport},
    settings::Settings,
    ui::{
        autocorrect_dialog::{load_entries, read_entries, save_user_entries, update_entry},
        layout_import::import_avro_layout,
        single_instance::{acquire, user_abstract_name, validate_user_abstract_name, Acquisition},
        top_bar::{migrate_legacy_at_startup, migrate_legacy_at_startup_with},
        updater::{
            evaluate_update, fetch_update_info_from, is_update_available, notification_for_result,
            parse_update_info, UpdateCheck, UpdateNotification, UPDATE_URL,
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
    let first = acquire(&name).unwrap();
    let guard = match first {
        Acquisition::Acquired(guard) => guard,
        Acquisition::AlreadyRunning => panic!("first acquisition was rejected"),
    };
    // Abstract sockets must not leave a filesystem entry to unlink on Drop.
    assert!(!dir.path().join(&name).exists());

    assert!(matches!(
        acquire(&name).unwrap(),
        Acquisition::AlreadyRunning
    ));
    drop(guard);

    let third = acquire(&name).unwrap();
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

    settings.previous_user_data_remains = true;
    assert!(migrate_legacy_at_startup(&mut settings, &home, &user).unwrap());
    assert!(user.join("autocorrect.json").is_file());
    assert!(!settings.previous_user_data_remains);
}

#[test]
fn startup_guard_does_not_call_migration_when_flag_is_false() {
    let mut settings = Settings {
        previous_user_data_remains: false,
        ..Settings::default()
    };
    let called = Cell::new(false);

    let result = migrate_legacy_at_startup_with(
        &mut settings,
        Path::new("home"),
        Path::new("user"),
        |_, _, _| {
            called.set(true);
            Ok(MigrationReport::default())
        },
    )
    .unwrap();

    assert!(!result);
    assert!(!called.get());
}

#[test]
fn migrated_flat_autocorrect_opens_in_editor() {
    let dir = TestDir::new("migrated-editor");
    let home = dir.path().join("home");
    let user = dir.path().join("user");
    let legacy = home.join(".OpenBangla-Keyboard");
    fs::create_dir_all(&legacy).unwrap();
    fs::write(legacy.join("autocorrect.json"), r#"{"a":"আ"}"#).unwrap();
    let mut settings = Settings::default();

    migrate_legacy(&home, &user, &mut settings).unwrap();

    // This is the same data-loading path used by the editor's show function.
    let entries = load_entries(
        &user.join("missing-system-autocorrect.json"),
        &user.join("autocorrect.json"),
    )
    .unwrap();
    assert_eq!(entries.user.get("a").map(String::as_str), Some("আ"));
    assert_eq!(entries.merged().get("a").map(String::as_str), Some("আ"));
}

#[test]
fn autocorrect_json_must_remain_a_flat_string_map() {
    let dir = TestDir::new("autocorrect-invalid");
    let path = dir.path().join("autocorrect.json");
    fs::write(&path, r#"{"nested":{"a":"b"}}"#).unwrap();

    assert!(read_entries(&path).is_err());
    assert!(load_entries(&path, &path).is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), r#"{"nested":{"a":"b"}}"#);
}

fn serve_once(status: &str, body: &str) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let status = status.to_owned();
    let body = body.to_owned();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 1024];
        let _ = stream.read(&mut request).unwrap();
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes()).unwrap();
    });
    (format!("http://{address}/UPDATES.json"), handle)
}

#[test]
fn rust_http_client_fetches_update_metadata() {
    let json = r#"{"updates":{"linux":{"open-url":"https://example.test/open","latest-version":"2.1.0","download-url":"https://example.test/download","changelog":"https://example.test/changes"}}}"#;
    let (url, server) = serve_once("200 OK", json);

    let info = fetch_update_info_from(&url).unwrap();
    server.join().unwrap();

    assert_eq!(info.latest_version, "2.1.0");
}

#[test]
fn rust_http_client_surfaces_request_errors() {
    let (url, server) = serve_once("500 Internal Server Error", "");

    let error = fetch_update_info_from(&url).unwrap_err();
    server.join().unwrap();

    assert!(error.contains("update request failed"), "{error}");
}

#[test]
fn automatic_update_errors_are_logged_but_not_shown() {
    let notification = notification_for_result(Err("offline".to_owned()), false, true);

    assert_eq!(notification, None);
}

#[test]
fn manual_update_errors_remain_visible() {
    let notification = notification_for_result(Err("offline".to_owned()), true, false);

    assert!(matches!(
        notification,
        Some(UpdateNotification::Error(message)) if message == "offline"
    ));
}

#[test]
fn abstract_socket_names_are_isolated_by_uid() {
    assert_eq!(
        user_abstract_name("com.openbangla.keyboard", 1000),
        "com.openbangla.keyboard.1000"
    );
    assert_ne!(
        user_abstract_name("com.openbangla.keyboard", 1000),
        user_abstract_name("com.openbangla.keyboard", 1001)
    );
}

#[test]
fn abstract_socket_name_validation_checks_the_uid_suffix_boundary() {
    // Linux reserves one byte of sun_path for the abstract-name NUL.
    assert!(validate_user_abstract_name(&"x".repeat(102), 1000).is_ok());
    let error = validate_user_abstract_name(&"x".repeat(103), 1000).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
}
