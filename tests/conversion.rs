use std::{
    env, fs,
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicUsize, Ordering},
};

use openbangla_keyboard::conversion::{convert_avro_v5, convert_layout_format, ConversionError};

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
    let output_dir = dir.path().join("output");
    fs::create_dir_all(&output_dir).unwrap();
    let valid =
        r#"{"info":{"layout":{"name":"Valid","version":"1"}},"layout":{"Key_A_Normal":"a"}}"#;
    let cases = [
        ("syntax", "{not valid json".to_owned()),
        ("form-feed", format!("\u{c}{valid}")),
        ("vertical-tab", format!("\u{b}{valid}")),
        ("non-breaking-space", format!("\u{a0}{valid}")),
        ("missing-info", r#"{"layout":{}}"#.to_owned()),
        (
            "missing-info-layout",
            r#"{"info":{},"layout":{}}"#.to_owned(),
        ),
        (
            "missing-layout-name",
            r#"{"info":{"layout":{"version":"1"}},"layout":{}}"#.to_owned(),
        ),
        (
            "non-string-key-value",
            r#"{"info":{"layout":{"name":"Bad","version":"1"}},"layout":{"Key_A_Normal":42}}"#
                .to_owned(),
        ),
        (
            "non-string-image",
            r#"{"info":{"layout":{"name":"Bad","version":"1","image0":42}},"layout":{}}"#
                .to_owned(),
        ),
    ];

    for (label, contents) in cases {
        let input = dir.path().join(format!("{label}.json"));
        let output = output_dir.join(format!("{label}.json"));
        fs::write(&input, contents).unwrap();
        fs::write(&output, "existing layout").unwrap();

        let result = convert_layout_format(&input, &output_dir);

        assert!(result.is_err(), "{label} input was accepted");
        assert_eq!(
            fs::read_to_string(output).unwrap(),
            "existing layout",
            "{label} input overwrote the destination"
        );
    }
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
fn avro_requires_exactly_one_avro_keyboard_root() {
    let dir = TestDir::new("xml-roots");
    let input = dir.path().join("multiple.avrolayout");
    fs::write(
        &input,
        "<AvroKeyboard><AvroKeyboardVersion>5</AvroKeyboardVersion></AvroKeyboard><AvroKeyboard><AvroKeyboardVersion>5</AvroKeyboardVersion></AvroKeyboard>",
    )
    .unwrap();

    let result = convert_avro_v5(&input, dir.path());

    assert!(matches!(result, Err(ConversionError::InvalidXml(_))));
    assert!(!dir.path().join("multiple.json").exists());

    let wrong_root = dir.path().join("wrong.avrolayout");
    fs::write(
        &wrong_root,
        "<NotAvroKeyboard><AvroKeyboardVersion>5</AvroKeyboardVersion></NotAvroKeyboard>",
    )
    .unwrap();
    assert!(matches!(
        convert_avro_v5(&wrong_root, dir.path()),
        Err(ConversionError::InvalidXml(_))
    ));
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
