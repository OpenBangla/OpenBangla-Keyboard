use std::{
    env, fs,
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicUsize, Ordering},
};

use openbangla_keyboard::conversion::{convert_avro_v5, convert_layout_format};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new(label: &str) -> Self {
        let path = env::temp_dir().join(format!(
            "openbangla-conversion-{label}-{}-{}",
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
fn converts_an_avro_version_five_layout() {
    let dir = TestDir::new("avro");
    let input = dir.path().join("sample.avrolayout");
    let output_dir = dir.path().join("output");
    fs::write(
        &input,
        r#"<?xml version="1.0"?>
<AvroKeyboard>
  <AvroKeyboardVersion>5</AvroKeyboardVersion>
  <LayoutName>Imported layout</LayoutName>
  <LayoutVersion>1.0</LayoutVersion>
  <DeveloperName>Example developer</DeveloperName>
  <DeveloperComment>Tom &amp; Jerry</DeveloperComment>
  <KeyData>
    <Key_A_Normal>a</Key_A_Normal>
    <Key_A_Shift>A</Key_A_Shift>
    <Key_OEM1_Normal>;</Key_OEM1_Normal>
    <Num1>১</Num1>
  </KeyData>
</AvroKeyboard>
"#,
    )
    .unwrap();

    let output = convert_avro_v5(&input, &output_dir).unwrap();
    let contents = fs::read_to_string(&output).unwrap();

    assert_eq!(output, output_dir.join("sample.json"));
    assert!(contents.contains("Imported layout"));
    assert!(contents.contains("Example developer"));
    assert!(contents.contains("Tom & Jerry"));
    assert!(contents.contains("Key_a_Normal"));
    assert!(contents.contains("Key_A_Normal"));
    assert!(contents.contains("Key_Semicolon_Normal"));
    assert!(contents.contains("Num1"));
    assert!(contents.contains("\"type\": \"fixed\""));
    assert!(contents.contains("\"version\": \"2\""));
}

#[test]
fn converts_old_layout_keys_and_metadata() {
    let dir = TestDir::new("old-layout");
    let input = dir.path().join("legacy.json");
    let output_dir = dir.path().join("output");
    fs::write(
        &input,
        r#"{
  "info": {"layout": {"name": "Legacy", "version": "1", "developer": {"name": "Dev"}}},
  "layout": {"Key_A_Normal": "a", "Key_BackBracket_Normal": "\\"}
}"#,
    )
    .unwrap();

    let output = convert_layout_format(&input, &output_dir).unwrap();
    let contents = fs::read_to_string(output).unwrap();

    assert!(contents.contains("Legacy"));
    assert!(contents.contains("Key_a_Normal"));
    assert!(contents.contains("Key_BackSlash_Normal"));
    assert!(contents.contains("\"type\": \"fixed\""));
    assert!(contents.contains("\"version\": \"2\""));
}

#[test]
fn invalid_layout_does_not_overwrite() {
    let dir = TestDir::new("invalid");
    let input = dir.path().join("broken.json");
    let output_dir = dir.path().join("output");
    fs::create_dir_all(&output_dir).unwrap();
    let output = output_dir.join("broken.json");
    fs::write(&input, "{not valid json").unwrap();
    fs::write(&output, "existing layout").unwrap();

    let result = convert_layout_format(&input, &output_dir);

    assert!(result.is_err());
    assert_eq!(fs::read_to_string(output).unwrap(), "existing layout");
}

#[test]
fn avro_images_use_the_legacy_zstd_base91_representation() {
    let dir = TestDir::new("image");
    let input = dir.path().join("image.avrolayout");
    fs::write(
        &input,
        "<AvroKeyboard><AvroKeyboardVersion>5</AvroKeyboardVersion><ImageNormalShift>aGVsbG8=</ImageNormalShift></AvroKeyboard>",
    )
    .unwrap();

    let output = convert_avro_v5(&input, dir.path()).unwrap();
    let contents = fs::read_to_string(output).unwrap();

    // Independently calculated from a raw zstd frame containing "hello".
    assert!(contents.contains("v7#aT)LAAAAAAA6yCAN/(*G$3"));
}

#[test]
fn unsupported_avro_version_is_rejected() {
    let dir = TestDir::new("unsupported");
    let input = dir.path().join("old.avrolayout");
    fs::write(
        &input,
        "<AvroKeyboard><AvroKeyboardVersion>4</AvroKeyboardVersion></AvroKeyboard>",
    )
    .unwrap();

    assert!(convert_avro_v5(&input, dir.path()).is_err());
}
