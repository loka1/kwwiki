//! Consistent, verified SQLite backups without the `sqlite3` CLI.
//!
//! The Toolforge runtime image does not ship `sqlite3`, so the scheduled backup
//! is this subcommand: `VACUUM INTO` produces a consistent copy from a read
//! transaction (safe while the five-minute refresh writes), the copy is checked
//! with `PRAGMA integrity_check` and `PRAGMA quick_check`, and only then is it
//! renamed to its final `kwwiki-<UTC stamp>.sqlite3` name. The newest
//! [`DEFAULT_KEEP`] archives are retained; nothing here touches the source.

use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};

/// Number of archives kept in the destination, newest first.
pub const DEFAULT_KEEP: usize = 7;
/// Prefix and suffix that identify an archive created by this module.
const ARCHIVE_PREFIX: &str = "kwwiki-";
const ARCHIVE_SUFFIX: &str = ".sqlite3";

#[derive(Debug)]
pub enum BackupError {
    MissingDatabase(PathBuf),
    NotAFile(PathBuf),
    ArchiveExists(PathBuf),
    NonUtf8Path(PathBuf),
    CheckFailed {
        pragma: &'static str,
        result: String,
    },
    Sqlite(rusqlite::Error),
    Io(std::io::Error),
}

impl fmt::Display for BackupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingDatabase(path) => write!(f, "database not found: {}", path.display()),
            Self::NotAFile(path) => write!(f, "database is not a regular file: {}", path.display()),
            Self::ArchiveExists(path) => {
                write!(
                    f,
                    "refusing to overwrite existing archive: {}",
                    path.display()
                )
            }
            Self::NonUtf8Path(path) => write!(f, "path is not valid UTF-8: {}", path.display()),
            Self::CheckFailed { pragma, result } => {
                write!(f, "PRAGMA {pragma} reported '{result}' on the archive")
            }
            Self::Sqlite(error) => error.fmt(f),
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for BackupError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sqlite(error) => Some(error),
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for BackupError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

impl From<std::io::Error> for BackupError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// Copy `db_path` into `dest_dir` under a fresh UTC timestamp and keep the
/// newest `keep` archives. Returns the final archive path.
pub fn run(db_path: &Path, dest_dir: &Path, keep: usize) -> Result<PathBuf, BackupError> {
    backup_at(db_path, dest_dir, keep, &utc_stamp(crate::time::now()))
}

/// Removes the temp archive unless the rename to the final name succeeded.
struct TempArchive {
    path: PathBuf,
    armed: bool,
}

impl TempArchive {
    fn disarm(mut self) {
        self.armed = false;
    }
}

impl Drop for TempArchive {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn backup_at(
    db_path: &Path,
    dest_dir: &Path,
    keep: usize,
    stamp: &str,
) -> Result<PathBuf, BackupError> {
    let metadata = fs::metadata(db_path).map_err(|error| match error.kind() {
        ErrorKind::NotFound => BackupError::MissingDatabase(db_path.to_path_buf()),
        _ => BackupError::Io(error),
    })?;
    if !metadata.is_file() {
        return Err(BackupError::NotAFile(db_path.to_path_buf()));
    }
    let db_literal = db_path
        .to_str()
        .ok_or_else(|| BackupError::NonUtf8Path(db_path.to_path_buf()))?;

    fs::create_dir_all(dest_dir)?;
    let final_path = dest_dir.join(format!("{ARCHIVE_PREFIX}{stamp}{ARCHIVE_SUFFIX}"));
    if final_path.exists() {
        return Err(BackupError::ArchiveExists(final_path));
    }

    let temp_path = dest_dir.join(format!(
        ".{ARCHIVE_PREFIX}{stamp}.{}.tmp",
        std::process::id()
    ));
    let temp = TempArchive {
        path: temp_path.clone(),
        armed: true,
    };
    let temp_literal = temp_path
        .to_str()
        .ok_or_else(|| BackupError::NonUtf8Path(temp_path.clone()))?;

    // VACUUM INTO reads the source in one transaction and writes a fresh,
    // fully checkpointed database: no journal or WAL file is needed beside it.
    let source = Connection::open_with_flags(db_literal, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    source.busy_timeout(std::time::Duration::from_secs(30))?;
    source.execute("VACUUM INTO ?1", [temp_literal])?;
    drop(source);

    verify(&temp_path)?;
    fs::rename(&temp_path, &final_path)?;
    temp.disarm();

    prune(dest_dir, keep)?;
    Ok(final_path)
}

/// Open the archive on its own connection and require both PRAGMAs to report
/// exactly `ok` (a corrupt database returns extra rows or another string).
fn verify(path: &Path) -> Result<(), BackupError> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    for pragma in ["integrity_check", "quick_check"] {
        let result: String = conn.query_row(&format!("PRAGMA {pragma}"), [], |row| row.get(0))?;
        if !result.eq_ignore_ascii_case("ok") {
            return Err(BackupError::CheckFailed { pragma, result });
        }
    }
    Ok(())
}

/// Fixed-width archive names sort chronologically, so name order is age order.
fn prune(dest_dir: &Path, keep: usize) -> Result<(), BackupError> {
    let keep = keep.max(1);
    let mut archives = Vec::new();
    for entry in fs::read_dir(dest_dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if name.starts_with(ARCHIVE_PREFIX) && name.ends_with(ARCHIVE_SUFFIX) {
            archives.push(name.to_owned());
        }
    }
    archives.sort_unstable_by(|a, b| b.cmp(a));
    for name in archives.into_iter().skip(keep) {
        fs::remove_file(dest_dir.join(name))?;
    }
    Ok(())
}

/// `YYYYmmddTHHMMSSZ` in UTC, the same shape as `date -u +%Y%m%dT%H%M%SZ`.
fn utc_stamp(ts: i64) -> String {
    let (y, m, d) = crate::time::civil_from_days(ts.div_euclid(86_400));
    let secs = ts.rem_euclid(86_400);
    format!(
        "{y:04}{m:02}{d:02}T{:02}{:02}{:02}Z",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seed(path: &Path) {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(
            "PRAGMA journal_mode=TRUNCATE;
             CREATE TABLE revisions (rev_id INTEGER PRIMARY KEY, title TEXT NOT NULL);
             INSERT INTO revisions (rev_id, title) VALUES (1, 'أ'), (2, 'ب'), (3, 'ج');",
        )
        .unwrap();
    }

    fn rows(path: &Path) -> i64 {
        let conn = Connection::open(path).unwrap();
        conn.query_row("SELECT count(*) FROM revisions", [], |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn utc_stamp_matches_utc_calendar() {
        assert_eq!(utc_stamp(0), "19700101T000000Z");
        assert_eq!(utc_stamp(1_700_000_000), "20231114T221320Z");
    }

    #[test]
    fn backup_copies_rows_and_passes_both_checks() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("kwwiki.db");
        seed(&db);
        let dest = dir.path().join("backups");

        let archive = backup_at(&db, &dest, DEFAULT_KEEP, "20260101T030000Z").unwrap();

        assert_eq!(archive, dest.join("kwwiki-20260101T030000Z.sqlite3"));
        assert_eq!(rows(&archive), 3);
        // No temp file survives a successful run.
        let leftovers: Vec<_> = fs::read_dir(&dest)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .filter(|name| name.to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "temp files left: {leftovers:?}");
    }

    #[test]
    fn retention_keeps_newest_archives() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("kwwiki.db");
        seed(&db);
        let dest = dir.path().join("backups");

        for day in 1..=5 {
            backup_at(&db, &dest, 3, &format!("2026010{day}T030000Z")).unwrap();
        }

        let mut names: Vec<String> = fs::read_dir(&dest)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec![
                "kwwiki-20260103T030000Z.sqlite3",
                "kwwiki-20260104T030000Z.sqlite3",
                "kwwiki-20260105T030000Z.sqlite3",
            ]
        );
    }

    #[test]
    fn duplicate_stamp_refuses_and_leaves_archive_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("kwwiki.db");
        seed(&db);
        let dest = dir.path().join("backups");
        let first = backup_at(&db, &dest, DEFAULT_KEEP, "20260101T030000Z").unwrap();
        let before = fs::read(&first).unwrap();

        let error = backup_at(&db, &dest, DEFAULT_KEEP, "20260101T030000Z").unwrap_err();

        assert!(matches!(error, BackupError::ArchiveExists(_)), "{error:?}");
        assert_eq!(fs::read(&first).unwrap(), before);
        assert_eq!(rows(&first), 3);
    }

    #[test]
    fn missing_database_errors_without_creating_it() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("absent.db");
        let error = backup_at(
            &db,
            &dir.path().join("backups"),
            DEFAULT_KEEP,
            "20260101T030000Z",
        )
        .unwrap_err();

        assert!(
            matches!(error, BackupError::MissingDatabase(_)),
            "{error:?}"
        );
        assert!(!db.exists());
        assert!(!dir.path().join("backups").exists());
    }
}
