//! Several Commands as one Undo step.

use starscript_core::{Command, Selection};

use crate::{EditError, Session};

/// Runs `commands` as one Undo step named `label`, then selects `selection` when given, so
/// redo restores it. A refused Command undoes the ones before it and brings back the
/// Selection the step began with. Refused while another Undo step is open.
pub(crate) fn run_step(
    session: &mut Session,
    label: &str,
    commands: Vec<Command>,
    selection: Option<Selection>,
) -> Result<(), EditError> {
    session.begin_step(label)?;
    for command in &commands {
        if let Err(err) = session.execute(command) {
            // Rolling back fails only when no Undo step is open, and one was opened above.
            let _ = session.rollback_step();
            return Err(err.into());
        }
    }
    if let Some(selection) = selection {
        session.select(selection);
    }
    session.commit_step()?;
    Ok(())
}
