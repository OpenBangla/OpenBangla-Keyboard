use std::{
    fs,
    path::{Path, PathBuf},
    process::{self, Command},
    sync::atomic::{AtomicUsize, Ordering},
};

use openbangla_keyboard::install::{
    install_trusted_with_executable_dir, install_with_executable_dir, InstallError, InstallOptions,
};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "openbangla-install-{label}-{}-{}",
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

fn make_fake_executables(directory: &Path) {
    use std::os::unix::fs::PermissionsExt;

    fs::create_dir_all(directory).unwrap();
    for name in ["ibus-openbangla", "openbangla-gui"] {
        let path = directory.join(name);
        fs::write(&path, format!("fake {name}")).unwrap();
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions).unwrap();
    }
}

fn assert_installed_executables(data_dir: &Path) {
    use std::os::unix::fs::PermissionsExt;

    for name in ["ibus-openbangla", "openbangla-gui"] {
        let path = data_dir.join(name);
        assert!(
            path.is_file(),
            "missing installed executable: {}",
            path.display()
        );
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_ne!(
            mode & 0o111,
            0,
            "installed file is not executable: {}",
            path.display()
        );
    }
}

#[test]
fn installer_uses_embedded_data_with_destdir() {
    let dir = TestDir::new("embedded");
    let destdir = dir.path().join("dest");
    let executable_dir = dir.path().join("cargo-bin");
    make_fake_executables(&executable_dir);
    let options = InstallOptions {
        prefix: PathBuf::from("/opt/openbangla"),
        destdir: Some(destdir.clone()),
    };

    install_trusted_with_executable_dir(&options, &executable_dir).unwrap();

    let prefix = destdir.join("opt/openbangla");
    let data_dir = prefix.join("share/openbangla-keyboard");
    assert_installed_executables(&data_dir);
    assert_eq!(
        fs::read(data_dir.join("layouts/Avro_Easy.json")).unwrap(),
        include_bytes!("../data/Avro_Easy.json")
    );
    assert_eq!(
        fs::read(data_dir.join("data/dictionary.json")).unwrap(),
        include_bytes!("../data/dictionary.json")
    );
    assert_eq!(
        fs::read(data_dir.join("icons/OpenBangla-Keyboard.png")).unwrap(),
        include_bytes!("../data/32.png")
    );
    assert_eq!(
        fs::read(prefix.join("share/icons/hicolor/48x48/apps/openbangla-keyboard.png")).unwrap(),
        include_bytes!("../data/48.png")
    );
    assert_eq!(
        fs::read(prefix.join("share/pixmaps/openbangla-keyboard.png")).unwrap(),
        include_bytes!("../data/1024.png")
    );
    assert_eq!(
        fs::read(data_dir.join("ibus-openbangla")).unwrap(),
        b"fake ibus-openbangla"
    );
    assert_eq!(
        fs::read(data_dir.join("openbangla-gui")).unwrap(),
        b"fake openbangla-gui"
    );

    let ibus_xml = fs::read_to_string(prefix.join("share/ibus/component/openbangla.xml")).unwrap();
    assert!(ibus_xml.contains("<version>2.0.0</version>"));
    assert!(ibus_xml
        .contains("<exec>/opt/openbangla/share/openbangla-keyboard/ibus-openbangla --ibus</exec>"));
    assert!(ibus_xml.contains(
        "<icon>/opt/openbangla/share/openbangla-keyboard/icons/OpenBangla-Keyboard.png</icon>"
    ));
    assert!(!ibus_xml.contains("@PROJECT_"));

    let desktop =
        fs::read_to_string(prefix.join("share/applications/openbangla-keyboard.desktop")).unwrap();
    assert!(desktop.contains("Exec=/opt/openbangla/share/openbangla-keyboard/openbangla-gui %f"));
    assert!(!desktop.contains("@PROJECT_"));

    assert!(prefix
        .join("share/metainfo/io.github.openbangla.keyboard.metainfo.xml")
        .is_file());
}

#[test]
fn installer_rejects_untrusted_destdir_before_writing() {
    let dir = TestDir::new("untrusted-destdir");
    let destdir = dir.path().join("dest");
    let executable_dir = dir.path().join("cargo-bin");
    make_fake_executables(&executable_dir);
    let options = InstallOptions {
        prefix: PathBuf::from("/usr"),
        destdir: Some(destdir.clone()),
    };

    let error = install_with_executable_dir(&options, &executable_dir).unwrap_err();

    assert!(error.to_string().contains("trusted"), "{error}");
    assert!(!destdir.exists());
}

#[test]
fn cli_rejects_untrusted_destdir() {
    let dir = TestDir::new("cli-untrusted-destdir");
    let destdir = dir.path().join("dest");
    let executable_dir = dir.path().join("cargo-bin");
    fs::create_dir_all(&executable_dir).unwrap();
    let helper = executable_dir.join("openbangla-keyboard-install");
    fs::copy(env!("CARGO_BIN_EXE_openbangla-keyboard-install"), &helper).unwrap();
    make_fake_executables(&executable_dir);

    let output = Command::new(helper)
        .args(["--prefix", "/usr", "--destdir"])
        .arg(&destdir)
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("trusted"));
    assert!(!destdir.exists());
}

#[test]
fn cli_help_advertises_only_trusted_destdir() {
    let dir = TestDir::new("cli-help");
    let executable_dir = dir.path().join("cargo-bin");
    fs::create_dir_all(&executable_dir).unwrap();
    let helper = executable_dir.join("openbangla-keyboard-install");
    fs::copy(env!("CARGO_BIN_EXE_openbangla-keyboard-install"), &helper).unwrap();

    let output = Command::new(helper).arg("--help").output().unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("--trusted-destdir DIR"));
    assert!(!stdout.contains("--destdir DIR"));
}

#[test]
fn cli_copies_sibling_executables_and_writes_matching_metadata() {
    let dir = TestDir::new("cli");
    let destdir = dir.path().join("dest");
    let executable_dir = dir.path().join("cargo-bin");
    fs::create_dir_all(&executable_dir).unwrap();
    let helper = executable_dir.join("openbangla-keyboard-install");
    fs::copy(env!("CARGO_BIN_EXE_openbangla-keyboard-install"), &helper).unwrap();
    make_fake_executables(&executable_dir);

    let output = Command::new(helper)
        .arg("--prefix")
        .arg("/usr")
        .arg("--trusted-destdir")
        .arg(&destdir)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "installer failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let data_dir = destdir.join("usr/share/openbangla-keyboard");
    assert_installed_executables(&data_dir);
    assert!(data_dir.join("data/regex.json").is_file());
    assert_eq!(
        fs::read(data_dir.join("ibus-openbangla")).unwrap(),
        b"fake ibus-openbangla"
    );
    assert_eq!(
        fs::read(data_dir.join("openbangla-gui")).unwrap(),
        b"fake openbangla-gui"
    );
    let ibus_xml =
        fs::read_to_string(destdir.join("usr/share/ibus/component/openbangla.xml")).unwrap();
    assert!(ibus_xml.contains("/usr/share/openbangla-keyboard/ibus-openbangla"));
    let desktop =
        fs::read_to_string(destdir.join("usr/share/applications/openbangla-keyboard.desktop"))
            .unwrap();
    assert!(desktop.contains("/usr/share/openbangla-keyboard/openbangla-gui"));
}

#[test]
fn installer_fails_clearly_when_sibling_executables_are_missing() {
    let dir = TestDir::new("missing-executable");
    let destdir = dir.path().join("dest");
    let options = InstallOptions {
        prefix: PathBuf::from("/usr"),
        destdir: Some(destdir.clone()),
    };

    let error = install_trusted_with_executable_dir(&options, dir.path()).unwrap_err();

    assert!(matches!(error, InstallError::MissingExecutable(_)));
    assert!(error.to_string().contains("ibus-openbangla"));
    assert!(!destdir.exists());
}

#[test]
fn installer_escapes_metadata_for_spaces_and_xml_characters() {
    let dir = TestDir::new("metadata-escaping");
    let destdir = dir.path().join("dest");
    let executable_dir = dir.path().join("cargo-bin");
    make_fake_executables(&executable_dir);
    let options = InstallOptions {
        prefix: PathBuf::from("/opt/open bangla&<test>"),
        destdir: Some(destdir.clone()),
    };

    install_trusted_with_executable_dir(&options, &executable_dir).unwrap();

    let prefix = destdir.join("opt/open bangla&<test>");
    let ibus_xml = fs::read_to_string(prefix.join("share/ibus/component/openbangla.xml")).unwrap();
    assert!(ibus_xml.contains("open bangla&amp;&lt;test&gt;"));
    assert!(!ibus_xml.contains("open bangla&<test>"));
    let desktop =
        fs::read_to_string(prefix.join("share/applications/openbangla-keyboard.desktop")).unwrap();
    assert!(desktop
        .contains("Exec=\"/opt/open bangla&<test>/share/openbangla-keyboard/openbangla-gui\" %f"));
}

#[test]
fn installer_rejects_placeholder_like_prefixes() {
    let dir = TestDir::new("placeholder-prefix");
    let destdir = dir.path().join("dest");
    let executable_dir = dir.path().join("cargo-bin");
    make_fake_executables(&executable_dir);
    let options = InstallOptions {
        prefix: PathBuf::from("/opt/@PROJECT_DATADIR@"),
        destdir: Some(destdir.clone()),
    };

    let error = install_trusted_with_executable_dir(&options, &executable_dir).unwrap_err();

    assert!(matches!(error, InstallError::InvalidPrefix(_)));
    assert!(!destdir.exists());
}

#[test]
fn installer_rejects_prefixes_that_cannot_be_desktop_executables() {
    let dir = TestDir::new("invalid-prefix");
    let destdir = dir.path().join("dest");
    let executable_dir = dir.path().join("cargo-bin");
    make_fake_executables(&executable_dir);
    let options = InstallOptions {
        prefix: PathBuf::from("/opt/open=bangla"),
        destdir: Some(destdir.clone()),
    };

    let error = install_trusted_with_executable_dir(&options, &executable_dir).unwrap_err();

    assert!(matches!(error, InstallError::InvalidPrefix(_)));
    assert!(!destdir.exists());
}

#[test]
fn installer_rejects_relative_and_parent_prefixes() {
    for (label, prefix) in [
        ("relative", "opt/openbangla"),
        ("parent", "/opt/../escape"),
        ("dot", "/opt/./escape"),
    ] {
        let dir = TestDir::new(label);
        let destdir = dir.path().join("dest");
        let executable_dir = dir.path().join("cargo-bin");
        make_fake_executables(&executable_dir);
        let options = InstallOptions {
            prefix: PathBuf::from(prefix),
            destdir: Some(destdir.clone()),
        };

        let error = install_trusted_with_executable_dir(&options, &executable_dir).unwrap_err();

        assert!(matches!(error, InstallError::InvalidPrefix(_)), "{prefix}");
        assert!(!destdir.exists(), "{prefix}");
    }
}

#[test]
fn installer_rejects_destdir_parent_components() {
    let dir = TestDir::new("destdir-parent");
    let executable_dir = dir.path().join("cargo-bin");
    make_fake_executables(&executable_dir);
    let options = InstallOptions {
        prefix: PathBuf::from("/usr"),
        destdir: Some(dir.path().join("dest/../escape")),
    };

    let error = install_trusted_with_executable_dir(&options, &executable_dir).unwrap_err();

    assert!(matches!(error, InstallError::InvalidDestination(_)));
    assert!(!dir.path().join("escape").exists());
}

#[test]
fn cli_accepts_a_relative_destdir() {
    let dir = TestDir::new("relative-destdir");
    let executable_dir = dir.path().join("cargo-bin");
    let helper = executable_dir.join("openbangla-keyboard-install");
    fs::create_dir_all(&executable_dir).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_openbangla-keyboard-install"), &helper).unwrap();
    make_fake_executables(&executable_dir);

    let output = Command::new(&helper)
        .current_dir(dir.path())
        .args(["--prefix", "/usr", "--trusted-destdir", "stage"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "installer failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(dir
        .path()
        .join("stage/usr/share/openbangla-keyboard/data/dictionary.json")
        .is_file());
}

#[test]
fn cli_accepts_normalized_relative_destdir() {
    for (label, destdir, expected) in [("dot", ".", "usr"), ("dot-stage", "./stage", "stage/usr")] {
        let dir = TestDir::new(label);
        let executable_dir = dir.path().join("cargo-bin");
        let helper = executable_dir.join("openbangla-keyboard-install");
        fs::create_dir_all(&executable_dir).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_openbangla-keyboard-install"), &helper).unwrap();
        make_fake_executables(&executable_dir);

        let output = Command::new(&helper)
            .current_dir(dir.path())
            .args(["--prefix", "/usr", "--trusted-destdir", destdir])
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "installer failed for {destdir}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(dir
            .path()
            .join(expected)
            .join("share/openbangla-keyboard/data/dictionary.json")
            .is_file());
    }
}

#[test]
fn installer_rejects_symlink_escape_below_destdir() {
    use std::os::unix::fs::symlink;

    let dir = TestDir::new("symlink-escape");
    let destdir = dir.path().join("dest");
    let outside = dir.path().join("outside");
    let executable_dir = dir.path().join("cargo-bin");
    fs::create_dir_all(&destdir).unwrap();
    fs::create_dir_all(&outside).unwrap();
    make_fake_executables(&executable_dir);
    symlink(&outside, destdir.join("usr")).unwrap();
    let options = InstallOptions {
        prefix: PathBuf::from("/usr"),
        destdir: Some(destdir),
    };

    let error = install_trusted_with_executable_dir(&options, &executable_dir).unwrap_err();

    assert!(matches!(error, InstallError::InvalidDestination(_)));
    assert!(!outside
        .join("share/openbangla-keyboard/data/dictionary.json")
        .exists());
}

#[test]
fn installer_allows_a_symlinked_destdir_root() {
    use std::os::unix::fs::symlink;

    let dir = TestDir::new("symlink-root");
    let actual_destdir = dir.path().join("actual-dest");
    let destdir_link = dir.path().join("dest-link");
    let executable_dir = dir.path().join("cargo-bin");
    fs::create_dir_all(&actual_destdir).unwrap();
    make_fake_executables(&executable_dir);
    symlink(&actual_destdir, &destdir_link).unwrap();
    let options = InstallOptions {
        prefix: PathBuf::from("/usr"),
        destdir: Some(destdir_link),
    };

    install_trusted_with_executable_dir(&options, &executable_dir).unwrap();

    assert!(actual_destdir
        .join("usr/share/openbangla-keyboard/data/dictionary.json")
        .is_file());
}
