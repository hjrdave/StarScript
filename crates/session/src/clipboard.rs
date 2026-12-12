//! What Copy and Cut take: branches of the Layer tree, as a versioned JSON text payload (no
//! image). A front end keeps it in memory and may mirror the text to the system clipboard.

use serde::{Deserialize, Serialize};
use starscript_core::Subtree;

/// Names the payload so other text on the system clipboard is never mistaken for groups.
const FORMAT: &str = "starscript/layers";
/// Bumped whenever the payload changes shape in a way an older app cannot read.
const VERSION: u32 = 1;

/// Copied Groups and Objects, in stacking order (bottom first), with their original ids.
#[derive(Clone, PartialEq, Debug)]
pub struct Clipboard {
    /// The copied branches, each with everything inside it.
    pub subtrees: Vec<Subtree>,
    /// The middle of the copied Objects' combined bounds, in Canvas units. Paste puts this
    /// point under the cursor. `None` when nothing copied has an extent.
    pub center: Option<[f64; 2]>,
    /// Whether any copied branch is an Object rather than a Group, so it needs a Group around it.
    pub has_objects: bool,
}

#[derive(Serialize, Deserialize)]
struct Payload {
    format: String,
    version: u32,
    #[serde(default)]
    center: Option<[f64; 2]>,
    layers: Vec<Subtree>,
}

impl Clipboard {
    /// A clipboard of `subtrees`, whose Objects' middle is `center`.
    pub fn new(subtrees: Vec<Subtree>, center: Option<[f64; 2]>) -> Self {
        let has_objects = subtrees.iter().any(|s| !s.node.is_group());
        Self {
            subtrees,
            center,
            has_objects,
        }
    }

    /// The payload as text, for the system clipboard or a file.
    #[allow(clippy::expect_used, reason = "a tree of plain data serialises")]
    pub fn to_text(&self) -> String {
        serde_json::to_string(&Payload {
            format: FORMAT.to_owned(),
            version: VERSION,
            center: self.center,
            layers: self.subtrees.clone(),
        })
        .expect("a tree of plain data serialises")
    }

    /// Reads text written by [`Clipboard::to_text`]. `None` for any other text, an empty
    /// payload or a version this app does not know.
    pub fn from_text(text: &str) -> Option<Self> {
        let payload: Payload = serde_json::from_str(text).ok()?;
        (payload.format == FORMAT && payload.version == VERSION && !payload.layers.is_empty())
            .then(|| Self::new(payload.layers, payload.center))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use starscript_core::{Group, Id, Node};

    fn group(name: &str) -> Subtree {
        Subtree {
            id: Id::new(),
            node: Node::Group(Group::new(name)),
            children: Vec::new(),
        }
    }

    #[test]
    fn the_text_round_trips() {
        let clipboard = Clipboard::new(vec![group("Pines")], Some([3.0, 4.0]));
        let text = clipboard.to_text();
        assert_eq!(Clipboard::from_text(&text), Some(clipboard));
    }

    #[test]
    fn other_text_and_other_versions_are_not_groups() {
        assert_eq!(Clipboard::from_text("hello"), None);
        assert_eq!(Clipboard::from_text("{}"), None);
        let text = Clipboard::new(vec![group("A")], None)
            .to_text()
            .replace("\"version\":1", "\"version\":99");
        assert_eq!(Clipboard::from_text(&text), None);
    }
}
