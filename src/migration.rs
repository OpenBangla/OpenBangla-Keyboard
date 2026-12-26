use std::{
    collections::HashMap,
    fmt, fs, io,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

#[cfg(target_os = "linux")]
use std::{
    ffi::CString,
    os::raw::{c_int, c_uint},
    os::unix::ffi::OsStrExt,
};

use crate::{
    conversion::{convert_layout_format, ConversionError},
    settings::Settings,
};

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

#[cfg(target_os = "linux")]
const AT_FDCWD: c_int = -100;
#[cfg(target_os = "linux")]
const RENAME_NOREPLACE: c_uint = 1;

#[cfg(target_os = "linux")]
extern "C" {
    fn renameat2(
        olddirfd: c_int,
        oldpath: *const std::os::raw::c_char,
        newdirfd: c_int,
        newpath: *const std::os::raw::c_char,
        flags: c_uint,
    ) -> c_int;
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MigrationReport {
    /// Destination paths for the legacy data files that were copied.
    pub copied_files: Vec<PathBuf>,
    /// Destination paths for layouts converted from the old JSON format.
    pub converted_layouts: Vec<PathBuf>,
    /// Always false: migration preserves the legacy source tree.
    pub legacy_dir_removed: bool,
}

#[derive(Debug)]
pub enum MigrationError {
    Io(io::Error),
    Conversion(ConversionError),
}

impl fmt::Display for MigrationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "legacy migration I/O error: {error}"),
            Self::Conversion(error) => {
                write!(formatter, "legacy layout conversion failed: {error}")
            }
        }
    }
}

impl std::error::Error for MigrationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Conversion(error) => Some(error),
        }
    }
}

impl From<io::Error> for MigrationError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<ConversionError> for MigrationError {
    fn from(error: ConversionError) -> Self {
        Self::Conversion(error)
    }
}

struct MigrationFile {
    destination: PathBuf,
    written: bool,
    source_contents: Vec<u8>,
}

/// Migrate data from `home/.OpenBangla-Keyboard` into the XDG user directory.
///
/// Known files are copied or converted only when the destination does not
/// contain different user data. An identical destination is accepted as an
/// already-completed migration. Conflicts remain in the legacy tree and keep
/// the completion flag true. The source tree is never modified or removed.
pub fn migrate_legacy(
    home: &Path,
    user: &Path,
    settings: &mut Settings,
) -> Result<MigrationReport, MigrationError> {
    let mut report = MigrationReport::default();
    if !settings.previous_user_data_remains {
        return Ok(report);
    }

    let legacy = home.join(".OpenBangla-Keyboard");
    match fs::metadata(&legacy) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => {
            return Err(MigrationError::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "legacy OpenBangla data path is not a directory",
            )))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(report),
        Err(error) => return Err(MigrationError::Io(error)),
    }

    // Keep the exact source bytes which were accounted for. The final scan
    // compares them again so a late edit or a newly created known-looking file
    // cannot be mistaken for a completed migration.
    let mut handled: HashMap<PathBuf, Vec<u8>> = HashMap::new();
    for file_name in ["phonetic-candidate-selection.json", "autocorrect.json"] {
        let source = legacy.join(file_name);
        let destination = user.join(file_name);
        if let Some(file) = copy_if_present(&source, &destination)? {
            handled.insert(source, file.source_contents.clone());
            if file.written {
                report.copied_files.push(file.destination);
            }
        }
    }

    let layouts_directory = legacy.join("Layouts");
    for source in json_files(&layouts_directory)? {
        if let Some(file) = convert_for_migration(&source, &user.join("layouts"))? {
            handled.insert(source, file.source_contents.clone());
            if file.written {
                report.converted_layouts.push(file.destination);
            }
        }
    }

    // Revalidate after all migration work. There is deliberately no recursive
    // deletion: entries created or changed during migration are preserved.
    let unhandled = unhandled_entries(&legacy, &handled)?;
    settings.previous_user_data_remains = !unhandled.is_empty();
    report.legacy_dir_removed = false;
    Ok(report)
}

fn unhandled_entries(
    legacy: &Path,
    handled: &HashMap<PathBuf, Vec<u8>>,
) -> io::Result<Vec<PathBuf>> {
    let mut unhandled = Vec::new();
    for entry in fs::read_dir(legacy)? {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        match entry.file_name().to_str() {
            Some("phonetic-candidate-selection.json") | Some("autocorrect.json")
                if file_type.is_file() && is_accounted(&path, handled) => {}
            Some("Layouts") if file_type.is_dir() => {
                for layout_entry in fs::read_dir(&path)? {
                    let layout_entry = layout_entry?;
                    let layout_path = layout_entry.path();
                    let is_direct_json = layout_entry.file_type()?.is_file()
                        && layout_path.extension().and_then(|value| value.to_str()) == Some("json");
                    if !is_direct_json || !is_accounted(&layout_path, handled) {
                        unhandled.push(layout_path);
                    }
                }
            }
            _ => unhandled.push(path),
        }
    }
    unhandled.sort();
    Ok(unhandled)
}

fn is_accounted(path: &Path, handled: &HashMap<PathBuf, Vec<u8>>) -> bool {
    handled
        .get(path)
        .and_then(|contents| fs::read(path).ok().map(|current| current == *contents))
        .unwrap_or(false)
}

fn copy_if_present(source: &Path, destination: &Path) -> io::Result<Option<MigrationFile>> {
    let metadata = match fs::symlink_metadata(source) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    // Wrong-type entries are unhandled, not a reason to block other files.
    if !metadata.file_type().is_file() {
        return Ok(None);
    }
    let contents = fs::read(source)?;
    if destination.exists() {
        if fs::read(destination)? == contents {
            return Ok(Some(MigrationFile {
                destination: destination.to_path_buf(),
                written: false,
                source_contents: contents,
            }));
        }
        return Ok(None);
    }
    if write_new_file(destination, &contents)? {
        return Ok(Some(MigrationFile {
            destination: destination.to_path_buf(),
            written: true,
            source_contents: contents,
        }));
    }
    // Another writer won the race. Never replace its file; accept it only if
    // it contains exactly the source bytes.
    if fs::read(destination)? == contents {
        Ok(Some(MigrationFile {
            destination: destination.to_path_buf(),
            written: false,
            source_contents: contents,
        }))
    } else {
        Ok(None)
    }
}

fn convert_for_migration(
    source: &Path,
    output_dir: &Path,
) -> Result<Option<MigrationFile>, MigrationError> {
    let source_contents = fs::read(source)?;
    let parent = output_dir.parent().unwrap_or(output_dir);
    let temporary = TemporaryDirectory::new(parent)?;
    let converted = convert_layout_format(source, temporary.path())?;
    let file_name = converted.file_name().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "converted layout has no file name",
        )
    })?;
    let destination = output_dir.join(file_name);
    let converted_contents = fs::read(&converted)?;

    if destination.exists() {
        if fs::read(&destination)? == converted_contents {
            return Ok(Some(MigrationFile {
                destination,
                written: false,
                source_contents,
            }));
        }
        return Ok(None);
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    if publish_new_file(&converted, &destination, |source, destination| {
        fs::hard_link(source, destination)
    })? {
        Ok(Some(MigrationFile {
            destination,
            written: true,
            source_contents,
        }))
    } else if fs::read(&destination)? == converted_contents {
        Ok(Some(MigrationFile {
            destination,
            written: false,
            source_contents,
        }))
    } else {
        Ok(None)
    }
}

#[cfg(target_os = "linux")]
fn rename_no_replace(source: &Path, destination: &Path) -> io::Result<()> {
    let source = CString::new(source.as_os_str().as_bytes()).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "migration path contains a NUL byte",
        )
    })?;
    let destination = CString::new(destination.as_os_str().as_bytes()).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "migration path contains a NUL byte",
        )
    })?;
    let result = unsafe {
        renameat2(
            AT_FDCWD,
            source.as_ptr(),
            AT_FDCWD,
            destination.as_ptr(),
            RENAME_NOREPLACE,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(target_os = "linux"))]
fn rename_no_replace(source: &Path, destination: &Path) -> io::Result<()> {
    // There is no renameat2 on non-Linux targets. Hard-link creation is an
    // atomic no-replace operation; if the filesystem does not support it,
    // return the error instead of using a check-then-rename sequence which
    // could overwrite a destination created by another process.
    fs::hard_link(source, destination)
}

/// Publish a fully written temporary file without replacing an existing
/// destination. Hard links are preferred; filesystems without hard-link
/// support use Linux's atomic no-replace rename operation instead. Other
/// targets retry atomic hard-link publication and fail closed if unsupported.
fn publish_new_file(
    temporary: &Path,
    destination: &Path,
    link: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> io::Result<bool> {
    publish_new_file_with_rename(temporary, destination, link, rename_no_replace)
}

fn publish_new_file_with_rename(
    temporary: &Path,
    destination: &Path,
    link: impl FnOnce(&Path, &Path) -> io::Result<()>,
    rename: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> io::Result<bool> {
    match link(temporary, destination) {
        Ok(()) => {
            fs::remove_file(temporary)?;
            Ok(true)
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            fs::remove_file(temporary)?;
            Ok(false)
        }
        Err(_) => match rename(temporary, destination) {
            Ok(()) => {
                // Linux rename removes the source; a hard-link fallback may not.
                if let Err(error) = fs::remove_file(temporary) {
                    if error.kind() != io::ErrorKind::NotFound {
                        return Err(error);
                    }
                }
                Ok(true)
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                fs::remove_file(temporary)?;
                Ok(false)
            }
            Err(error) => Err(error),
        },
    }
}

/// Write a new file without replacing an existing destination. Hard-link
/// publication falls back to an atomic no-replace rename when necessary.
fn write_new_file(destination: &Path, contents: &[u8]) -> io::Result<bool> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    let name = destination
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("migration");
    let parent = destination.parent().unwrap_or_else(|| Path::new("."));

    for _ in 0..128 {
        let id = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temporary = parent.join(format!(".{name}.{}.{id}.tmp", std::process::id()));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(mut handle) => {
                let result = (|| -> io::Result<bool> {
                    handle.write_all(contents)?;
                    handle.sync_all()?;
                    drop(handle);
                    publish_new_file(&temporary, destination, |source, destination| {
                        fs::hard_link(source, destination)
                    })
                })();
                if result.is_err() {
                    let _ = fs::remove_file(&temporary);
                }
                return result;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }

    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not allocate a temporary migration file",
    ))
}

struct TemporaryDirectory(PathBuf);

impl TemporaryDirectory {
    fn new(parent: &Path) -> io::Result<Self> {
        fs::create_dir_all(parent)?;
        for _ in 0..128 {
            let id = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!(".openbangla-migration-{}-{id}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not allocate a temporary migration directory",
        ))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TemporaryDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn json_files(directory: &Path) -> io::Result<Vec<PathBuf>> {
    match fs::symlink_metadata(directory) {
        Ok(metadata) if metadata.file_type().is_dir() => {}
        Ok(_) => return Ok(Vec::new()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    }
    let entries = fs::read_dir(directory)?;
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_file()
            && path.extension().and_then(|value| value.to_str()) == Some("json")
        {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hard_link_failure_uses_atomic_no_replace_fallback() {
        let root = std::env::temp_dir().join(format!(
            "openbangla-migration-link-fallback-{}",
            std::process::id()
        ));
        let _temporary_dir = TemporaryDirectory::new(&root).unwrap();
        let directory = _temporary_dir.path().to_path_buf();
        let temporary = directory.join("source");
        let destination = directory.join("destination");
        fs::write(&temporary, b"migrated").unwrap();

        let written = publish_new_file(&temporary, &destination, |_, _| {
            Err(io::Error::from_raw_os_error(95))
        })
        .unwrap();

        assert!(written);
        assert_eq!(fs::read(&destination).unwrap(), b"migrated");
        assert!(!temporary.exists());

        let temporary = directory.join("source-existing");
        let destination = directory.join("destination-existing");
        fs::write(&temporary, b"new").unwrap();
        fs::write(&destination, b"existing").unwrap();
        let written = publish_new_file(&temporary, &destination, |_, _| {
            Err(io::Error::from_raw_os_error(95))
        })
        .unwrap();
        assert!(!written);
        assert_eq!(fs::read(&destination).unwrap(), b"existing");
        assert!(!temporary.exists());
    }

    #[test]
    fn fallback_success_removes_temporary_file_when_rename_leaves_it() {
        let root = std::env::temp_dir().join(format!(
            "openbangla-migration-fallback-cleanup-{}",
            std::process::id()
        ));
        let _temporary_dir = TemporaryDirectory::new(&root).unwrap();
        let directory = _temporary_dir.path().to_path_buf();
        let temporary = directory.join("source");
        let destination = directory.join("destination");
        fs::write(&temporary, b"migrated").unwrap();

        let written = publish_new_file_with_rename(
            &temporary,
            &destination,
            |_, _| Err(io::Error::from_raw_os_error(95)),
            // Model the non-Linux hard-link fallback, which leaves the source.
            |source, destination| fs::hard_link(source, destination),
        )
        .unwrap();

        assert!(written);
        assert_eq!(fs::read(&destination).unwrap(), b"migrated");
        assert!(!temporary.exists());
    }
}
