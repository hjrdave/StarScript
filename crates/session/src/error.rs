//! Why a Session operation changed nothing.

use starscript_core::{CommandError, ExecuteError, HistoryError, Id};

/// Why a Session operation was refused. The Session never shows messages: a front end words
/// these for its own people (StarScript Desktop shows them as toasts).
#[derive(Debug, thiserror::Error)]
pub enum EditError {
    /// A Command, or the History, refused it.
    #[error(transparent)]
    Refused(#[from] ExecuteError),
    /// The Canvas can't be deleted; another board has to become the Canvas first.
    #[error("the Canvas can't be deleted")]
    DeleteCanvas,
    /// The Group or Object `0` is locked, so the Selection can't move.
    #[error("{0} is locked")]
    Locked(Id),
    /// The Group or Object `0` is pinned to the Canvas, so the Selection can't move.
    #[error("{0} is pinned to the Canvas")]
    Pinned(Id),
}

impl From<CommandError> for EditError {
    fn from(err: CommandError) -> Self {
        Self::Refused(err.into())
    }
}

impl From<HistoryError> for EditError {
    fn from(err: HistoryError) -> Self {
        Self::Refused(err.into())
    }
}
