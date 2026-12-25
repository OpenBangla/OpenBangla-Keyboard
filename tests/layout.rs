use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicUsize, Ordering},
};

use openbangla_keyboard::layout::{discover_layouts, LayoutType};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new(label: &str) -> Self {
        let path = env::temp_dir().join(format!(
            "openbangla-layout-{label}-{}-{}",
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
fn discovers_the_six_bundled_layouts() {
    let user = TestDir::new("bundled-user");
    let system = Path::new(env!("CARGO_MANIFEST_DIR")).join("data");

    let layouts = discover_layouts(&system, user.path()).unwrap();
    let names: BTreeSet<&str> = layouts.iter().map(|layout| layout.name.as_str()).collect();

    assert_eq!(
        names,
        BTreeSet::from([
            "Avro Easy",
            "Avro Phonetic",
            "Borno",
            "Munir Optima",
            "National (Jatiya)",
            "Probhat",
        ])
    );
    assert_eq!(layouts.len(), 6);
    assert!(layouts.iter().all(|layout| layout.path.is_file()));

    let avro = layouts
        .iter()
        .find(|layout| layout.name == "Avro Phonetic")
        .unwrap();
    assert_eq!(avro.layout_type, LayoutType::Phonetic);
    assert_eq!(avro.file_version, 2);
    assert_eq!(avro.version, "4");
}

#[test]
fn discovers_layouts_below_data_directories() {
    let system = TestDir::new("data-system");
    let user = TestDir::new("data-user");
    fs::create_dir_all(system.path().join("layouts")).unwrap();
    fs::create_dir_all(user.path().join("layouts")).unwrap();
    write_layout(&system.path().join("layouts").join("system.json"), "System");
    write_layout(&user.path().join("layouts").join("user.json"), "User");

    let layouts = discover_layouts(system.path(), user.path()).unwrap();

    assert_eq!(layouts.len(), 2);
    assert!(layouts.iter().any(|layout| layout.name == "System"));
    assert!(layouts.iter().any(|layout| layout.name == "User"));
}

#[test]
fn user_layout_takes_precedence_over_system_layout() {
    let system = TestDir::new("system");
    let user = TestDir::new("user");
    write_layout(&system.path().join("same.json"), "Same layout");
    write_layout(&user.path().join("same.json"), "Same layout");

    let layouts = discover_layouts(system.path(), user.path()).unwrap();

    assert_eq!(layouts.len(), 1);
    assert_eq!(layouts[0].path, user.path().join("same.json"));
}
