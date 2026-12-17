//! The Frame in a Map file (ADR 0041): its settings as JSON under the `frame` meta key, which a
//! Map without one doesn't have.

use rusqlite::{Connection, Transaction};

use crate::frame::Frame;

use super::FileError;
use super::sqlite::{read_meta, write_meta};

const KEY: &str = "frame";

/// Reads the Frame, refusing one with settings out of range.
pub(super) fn read(conn: &Connection) -> Result<Option<Frame>, FileError> {
    let damaged = |why: String| FileError::Damaged(format!("the Frame: {why}"));
    let Some(json) = read_meta::<String>(conn, KEY)? else {
        return Ok(None);
    };
    let frame: Frame = serde_json::from_str(&json).map_err(|err| damaged(err.to_string()))?;
    match frame.problem() {
        Some(problem) => Err(damaged(problem)),
        None => Ok(Some(frame)),
    }
}

/// Writes the Frame if it changed since `saved`.
#[allow(clippy::expect_used, reason = "a Frame serialises")]
pub(super) fn write(
    tx: &Transaction<'_>,
    frame: Option<&Frame>,
    saved: Option<&Frame>,
) -> Result<(), FileError> {
    if frame == saved {
        return Ok(());
    }
    match frame {
        Some(frame) => {
            let json = serde_json::to_string(frame).expect("a Frame serialises");
            write_meta(tx, KEY, &json)?;
        }
        None => {
            tx.execute("DELETE FROM meta WHERE key = ?1", [KEY])?;
        }
    }
    Ok(())
}
