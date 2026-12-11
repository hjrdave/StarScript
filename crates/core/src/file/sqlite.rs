//! Opening a Map file's database safely, and its `meta` table.

use std::path::Path;

use rusqlite::config::DbConfig;
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction};

use super::{APPLICATION_ID, FileError, FormatVersion};

/// Opens an existing database file.
pub(super) fn connect(path: &Path, access: OpenFlags) -> Result<Connection, FileError> {
    if !path.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("{} does not exist", path.display()),
        )
        .into());
    }
    let conn = Connection::open_with_flags(path, access | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    harden(&conn)?;
    if access.contains(OpenFlags::SQLITE_OPEN_READ_WRITE) {
        configure(&conn)?;
    }
    Ok(conn)
}

/// The tables every Map file has. A newer minor format may add others, which are kept.
const TABLES: [&str; 4] = ["meta", "nodes", "blobs", "embedded"];

/// A Map file can come from anyone, so its schema is not trusted (SQLite's guidance for
/// untrusted databases). Nothing a file stores runs: no triggers, no views, and no
/// functions with side effects in its schema. The file is refused if it has a view or
/// trigger, or one of [`TABLES`] is something other than a table.
fn harden(conn: &Connection) -> Result<(), FileError> {
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER, false)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_VIEW, false)?;
    conn.pragma_update(None, "cell_size_check", true)?;
    let mut statement = conn
        .prepare("SELECT type, name FROM sqlite_schema")
        .map_err(not_a_map_file)?;
    let mut rows = statement.query([]).map_err(not_a_map_file)?;
    while let Some(row) = rows.next().map_err(not_a_map_file)? {
        let kind: String = row.get(0)?;
        let name: String = row.get(1)?;
        let expected = match kind.as_str() {
            "table" => true,
            "index" => !TABLES.contains(&name.as_str()),
            _ => false,
        };
        if !expected {
            return Err(FileError::Damaged(format!(
                "the file holds a {kind} called {name}"
            )));
        }
    }
    Ok(())
}

/// A rollback journal keeps the Map in one file between saves, and full syncs make each
/// committed save durable.
pub(super) fn configure(conn: &Connection) -> Result<(), FileError> {
    conn.pragma_update(None, "journal_mode", "DELETE")
        .map_err(not_a_map_file)?;
    conn.pragma_update(None, "synchronous", "FULL")?;
    Ok(())
}

fn not_a_map_file(err: rusqlite::Error) -> FileError {
    match err.sqlite_error_code() {
        Some(rusqlite::ErrorCode::NotADatabase) => FileError::NotAMapFile,
        _ => FileError::Sqlite(err),
    }
}

pub(super) fn read_version(conn: &Connection) -> Result<FormatVersion, FileError> {
    let id: i32 = conn
        .pragma_query_value(None, "application_id", |row| row.get(0))
        .map_err(not_a_map_file)?;
    if id != APPLICATION_ID {
        return Err(FileError::NotAMapFile);
    }
    let text: String = read_meta(conn, "format_version")?
        .ok_or_else(|| FileError::Damaged("the format version is missing".into()))?;
    text.parse()
        .map_err(|()| FileError::Damaged(format!("bad format version {text:?}")))
}

pub(super) fn read_meta<T: rusqlite::types::FromSql>(
    conn: &Connection,
    key: &str,
) -> Result<Option<T>, FileError> {
    Ok(conn
        .query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .optional()?)
}

pub(super) fn write_meta(
    tx: &Transaction<'_>,
    key: &str,
    value: impl rusqlite::ToSql,
) -> Result<(), FileError> {
    tx.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        rusqlite::params![key, value],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests may panic on failure")]

    use super::super::SCHEMA;
    use super::*;

    #[test]
    fn every_connection_is_hardened() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("world.ssmap");
        Connection::open(&path)
            .unwrap()
            .execute_batch(SCHEMA)
            .unwrap();
        for access in [
            OpenFlags::SQLITE_OPEN_READ_ONLY,
            OpenFlags::SQLITE_OPEN_READ_WRITE,
        ] {
            let conn = connect(&path, access).unwrap();
            let on = |config| conn.db_config(config).unwrap();
            assert!(on(DbConfig::SQLITE_DBCONFIG_DEFENSIVE));
            assert!(!on(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA));
            assert!(!on(DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER));
            assert!(!on(DbConfig::SQLITE_DBCONFIG_ENABLE_VIEW));
            let check: bool = conn
                .pragma_query_value(None, "cell_size_check", |row| row.get(0))
                .unwrap();
            assert!(check);
        }
    }
}
