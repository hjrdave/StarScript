//! The Map settings kept as JSON under a meta key of their own, which a Map without one doesn't
//! have: the Frame (ADR 0041) and the Grid (ADR 0042).

use rusqlite::{Connection, Transaction};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::frame::Frame;
use crate::grid::Grid;

use super::FileError;
use super::sqlite::{read_meta, write_meta};

/// A Map setting stored under its own meta key.
pub(super) trait Setting: Serialize + DeserializeOwned + PartialEq {
    /// The meta key.
    const KEY: &'static str;
    /// Its name in a damaged file's message.
    const NAME: &'static str;
    /// What is wrong with it, if anything.
    fn problem(&self) -> Option<String>;
}

impl Setting for Frame {
    const KEY: &'static str = "frame";
    const NAME: &'static str = "the Frame";
    fn problem(&self) -> Option<String> {
        Frame::problem(self)
    }
}

impl Setting for Grid {
    const KEY: &'static str = "grid";
    const NAME: &'static str = "the Grid";
    fn problem(&self) -> Option<String> {
        Grid::problem(self)
    }
}

/// Reads the setting, refusing one with values out of range.
pub(super) fn read<T: Setting>(conn: &Connection) -> Result<Option<T>, FileError> {
    let damaged = |why: String| FileError::Damaged(format!("{}: {why}", T::NAME));
    let Some(json) = read_meta::<String>(conn, T::KEY)? else {
        return Ok(None);
    };
    let value: T = serde_json::from_str(&json).map_err(|err| damaged(err.to_string()))?;
    match value.problem() {
        Some(problem) => Err(damaged(problem)),
        None => Ok(Some(value)),
    }
}

/// Writes the setting if it changed since `saved`.
#[allow(clippy::expect_used, reason = "a Frame and a Grid serialise")]
pub(super) fn write<T: Setting>(
    tx: &Transaction<'_>,
    value: Option<&T>,
    saved: Option<&T>,
) -> Result<(), FileError> {
    if value == saved {
        return Ok(());
    }
    match value {
        Some(value) => {
            let json = serde_json::to_string(value).expect("a Frame and a Grid serialise");
            write_meta(tx, T::KEY, &json)?;
        }
        None => {
            tx.execute("DELETE FROM meta WHERE key = ?1", [T::KEY])?;
        }
    }
    Ok(())
}
