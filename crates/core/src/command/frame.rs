//! The Command that sets, changes or removes the Frame (ADR 0041).

use crate::frame::Frame;
use crate::op::Op;

use super::CommandError;

/// Replaces the Frame with `frame`, or with `None` removes it.
pub(super) fn set_frame(frame: Option<&Frame>) -> Result<Vec<Op>, CommandError> {
    if let Some(problem) = frame.and_then(Frame::problem) {
        return Err(CommandError::InvalidFrame(problem));
    }
    Ok(vec![Op::SetFrame {
        frame: frame.cloned().map(Box::new),
    }])
}
