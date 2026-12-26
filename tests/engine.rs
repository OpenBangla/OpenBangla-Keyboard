use std::{
    env, fs,
    path::PathBuf,
    process,
    sync::atomic::{AtomicUsize, Ordering},
};

use openbangla_keyboard::{
    engine::{Engine, KeyAction},
    ibus::keycode::{
        KEY_ALT_R, KEY_BACKSPACE, KEY_DOWN, KEY_LEFT, KEY_RETURN, KEY_RIGHT, KEY_TAB, KEY_UP,
        MOD1_MASK, RELEASE_MASK,
    },
};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let path = env::temp_dir().join(format!(
            "openbangla-engine-{}-{}",
            process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn phonetic_engine() -> (Engine, TestDir) {
    let dir = TestDir::new();
    let mut config = riti::config::Config::default();
    assert!(config.set_layout_file_path("avro_phonetic"));
    assert!(config.set_user_dir(dir.0.to_str().unwrap()));
    config.set_phonetic_suggestion(true);
    (Engine::new(config), dir)
}

fn type_ascii(engine: &mut Engine, text: &str) {
    for byte in text.bytes() {
        assert!(engine.handle_key(byte as u32, 0).handled);
    }
}

fn ignored() -> KeyAction {
    KeyAction {
        handled: false,
        commit: None,
    }
}

fn handled() -> KeyAction {
    KeyAction {
        handled: true,
        commit: None,
    }
}

#[test]
fn avro_phonetic_matches_the_upstream_fixture() {
    let (mut engine, _dir) = phonetic_engine();
    type_ascii(&mut engine, "help");

    assert_eq!(
        engine.suggestions(),
        vec!["হেল্প".to_owned(), "🆘".to_owned()]
    );
    assert_eq!(engine.preedit(), Some("হেল্প".to_owned()));
}

#[test]
fn key_release_and_altgr_are_handled() {
    let (mut engine, _dir) = phonetic_engine();

    assert_eq!(engine.handle_key(b'h' as u32, RELEASE_MASK), ignored());
    assert!(engine.suggestions().is_empty());

    // A right Alt press is tracked even when there is no input session.
    assert_eq!(engine.handle_key(KEY_ALT_R, MOD1_MASK), ignored());
    assert_eq!(engine.handle_key(b'h' as u32, MOD1_MASK), handled());
    let before_release = engine.suggestions();
    assert_eq!(engine.handle_key(b'h' as u32, RELEASE_MASK), ignored());
    assert_eq!(engine.suggestions(), before_release);

    // Releasing right Alt clears the tracked state. Left Alt then commits
    // the existing composition instead of inserting another character.
    assert_eq!(
        engine.handle_key(KEY_ALT_R, RELEASE_MASK | MOD1_MASK),
        ignored()
    );
    let rejected = engine.handle_key(b'a' as u32, MOD1_MASK);
    assert!(!rejected.handled);
    assert!(rejected.commit.is_some());
    assert!(engine.suggestions().is_empty());
}

#[test]
fn backspace_enter_and_reset_manage_the_input_session() {
    let (mut engine, _dir) = phonetic_engine();
    type_ascii(&mut engine, "he");

    assert_eq!(engine.handle_key(KEY_BACKSPACE, 0), handled());
    assert_eq!(engine.preedit(), Some("হ".to_owned()));
    assert_eq!(engine.handle_key(KEY_BACKSPACE, 0), handled());
    assert!(engine.suggestions().is_empty());
    assert!(!engine.ongoing_input_session());

    type_ascii(&mut engine, "he");
    let enter = engine.handle_key(KEY_RETURN, 0);
    assert!(!enter.handled);
    assert!(enter.commit.is_some());
    assert!(!engine.ongoing_input_session());
    assert!(engine.suggestions().is_empty());

    type_ascii(&mut engine, "h");
    engine.reset();
    assert!(!engine.ongoing_input_session());
    assert!(engine.suggestions().is_empty());
    assert_eq!(engine.preedit(), None);
}

#[test]
fn tab_and_arrows_move_the_candidate_selection() {
    let (mut engine, _dir) = phonetic_engine();
    type_ascii(&mut engine, "help");

    assert_eq!(engine.handle_key(KEY_TAB, 0), handled());
    assert_eq!(engine.selected_index(), 1);
    assert_eq!(engine.preedit(), Some("🆘".to_owned()));

    engine.set_candidate_horizontal(false);
    assert_eq!(engine.handle_key(KEY_DOWN, 0), handled());
    assert_eq!(engine.selected_index(), 0);
    assert_eq!(engine.handle_key(KEY_UP, 0), handled());
    assert_eq!(engine.selected_index(), 1);

    engine.set_candidate_horizontal(true);
    assert_eq!(engine.handle_key(KEY_LEFT, 0), handled());
    assert_eq!(engine.selected_index(), 0);
    assert_eq!(engine.handle_key(KEY_RIGHT, 0), handled());
    assert_eq!(engine.selected_index(), 1);
}

#[test]
fn auxiliary_text_and_candidate_clicks_use_the_requested_index() {
    let (mut engine, _dir) = phonetic_engine();
    type_ascii(&mut engine, "help");

    assert_eq!(engine.auxiliary_text(), Some("help".to_owned()));
    assert_eq!(engine.commit_candidate(99), None);
    assert!(engine.ongoing_input_session());
    assert_eq!(engine.commit_candidate(1), Some("🆘".to_owned()));
    assert!(!engine.ongoing_input_session());
    assert!(engine.suggestions().is_empty());
    assert_eq!(engine.auxiliary_text(), None);
}

#[test]
fn navigation_and_space_commit_when_they_cannot_move_selection() {
    let (mut engine, _dir) = phonetic_engine();
    type_ascii(&mut engine, "help");
    engine.set_candidate_horizontal(false);

    let right = engine.handle_key(KEY_RIGHT, 0);
    assert!(!right.handled);
    assert!(right.commit.is_some());
    assert!(!engine.ongoing_input_session());

    type_ascii(&mut engine, "help");
    let space = engine.handle_key(0x020, 0);
    assert!(!space.handled);
    assert!(space.commit.is_some());
    assert!(!engine.ongoing_input_session());
}
