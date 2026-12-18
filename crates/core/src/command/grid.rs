//! The Command that sets, changes, hides or removes the Grid (ADR 0042).

use crate::grid::Grid;
use crate::op::Op;

use super::CommandError;

/// Replaces the Grid with `grid`, or with `None` removes it.
pub(super) fn set_grid(grid: Option<&Grid>) -> Result<Vec<Op>, CommandError> {
    if let Some(problem) = grid.and_then(Grid::problem) {
        return Err(CommandError::InvalidGrid(problem));
    }
    Ok(vec![Op::SetGrid {
        grid: grid.cloned().map(Box::new),
    }])
}
