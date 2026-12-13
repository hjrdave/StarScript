//! The `nodes` table: one row per Group and Object, written incrementally and read back.

use std::collections::HashMap;

use rusqlite::{Connection, Transaction};
use uuid::Uuid;

use super::{FileError, SaveStats, blob};
use crate::id::Id;
use crate::map::{MAX_NESTING, Map, Subtree};
use crate::node::{Node, Object, ObjectKind};

const UPSERT_NODE: &str = "
    INSERT INTO nodes (id, parent, ord, kind, props, geometry) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
    ON CONFLICT (id) DO UPDATE SET
        parent = excluded.parent,
        ord = excluded.ord,
        kind = excluded.kind,
        props = excluded.props,
        geometry = excluded.geometry
";

/// The saved state of one row, to tell what changed since.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct SavedRow {
    /// [`Map::version`] when it was saved.
    version: u64,
    parent: Option<Id>,
    ord: usize,
}

/// Writes rows for new and changed nodes, moves rows whose place changed, deletes rows of
/// removed nodes, and returns the new saved state.
pub(super) fn write_nodes(
    tx: &Transaction<'_>,
    map: &Map,
    saved: &HashMap<Id, SavedRow>,
) -> Result<(SaveStats, HashMap<Id, SavedRow>), FileError> {
    let mut stats = SaveStats::default();
    let mut next = HashMap::with_capacity(map.entries.len());
    let mut upsert = tx.prepare_cached(UPSERT_NODE)?;
    let mut place = tx.prepare_cached("UPDATE nodes SET parent = ?2, ord = ?3 WHERE id = ?1")?;

    let mut stack: Vec<Option<Id>> = vec![None];
    while let Some(parent) = stack.pop() {
        for (ord, &id) in map.children(parent).iter().enumerate() {
            let row = SavedRow {
                version: map.version(id).ok_or_else(|| unlisted(id))?,
                parent,
                ord,
            };
            match saved.get(&id) {
                Some(old) if *old == row => {}
                Some(old) if old.version == row.version => {
                    place.execute(rusqlite::params![
                        id_bytes(id),
                        parent.map(id_bytes),
                        ord as i64
                    ])?;
                    stats.moved += 1;
                }
                _ => {
                    let node = map.node(id).ok_or_else(|| unlisted(id))?;
                    let (kind, props, geometry) = encode_node(node);
                    upsert.execute(rusqlite::params![
                        id_bytes(id),
                        parent.map(id_bytes),
                        ord as i64,
                        kind,
                        props,
                        geometry,
                    ])?;
                    stats.written += 1;
                }
            }
            next.insert(id, row);
            if map.node(id).is_some_and(Node::is_group) {
                stack.push(Some(id));
            }
        }
    }

    let mut delete = tx.prepare_cached("DELETE FROM nodes WHERE id = ?1")?;
    for id in saved.keys().filter(|id| !next.contains_key(id)) {
        delete.execute([id_bytes(*id)])?;
        stats.deleted += 1;
    }
    Ok((stats, next))
}

/// The error for a node its parent lists but the Map lacks, which a consistent Map never has.
fn unlisted(id: Id) -> FileError {
    FileError::Damaged(format!("node {id} is listed but missing"))
}

/// The `kind`, `props` and `geometry` columns of a node.
#[allow(clippy::expect_used, reason = "a node serialises")]
fn encode_node(node: &Node) -> (&'static str, String, Option<Vec<u8>>) {
    let to_json = |node: &Node| serde_json::to_string(node).expect("a node serialises");
    match node {
        Node::Group(_) => ("layer", to_json(node), None),
        Node::Object(object) => match object.kind.stored_geometry() {
            None => (object.kind.name(), to_json(node), None),
            Some(geometry) => {
                let stripped = Node::Object(Object {
                    name: object.name.clone(),
                    locked: object.locked,
                    visible: object.visible,
                    opacity: object.opacity,
                    move_locked: object.move_locked,
                    membership: object.membership,
                    attached: object.attached,
                    kind: object.kind.without_geometry(),
                    link: object.link,
                    extra: object.extra.clone(),
                });
                let mut props = serde_json::to_value(&stripped).expect("a node serialises");
                if let Some(kind) = props.get_mut("kind").and_then(|kind| kind.as_object_mut()) {
                    kind.remove("geometry");
                }
                (
                    object.kind.name(),
                    props.to_string(),
                    Some(blob::encode(geometry)),
                )
            }
        },
    }
}

/// Reads every row back into the top-level Groups, and the saved state of each row.
pub(super) fn read_nodes(
    conn: &Connection,
) -> Result<(Vec<Subtree>, HashMap<Id, SavedRow>), FileError> {
    let mut by_parent: HashMap<Option<Id>, Vec<(i64, Subtree)>> = HashMap::new();
    let mut saved = HashMap::new();
    let mut statement = conn.prepare("SELECT id, parent, ord, kind, props, geometry FROM nodes")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let id = id_from(row.get_ref(0)?.as_blob()?)?;
        let parent = row
            .get_ref(1)?
            .as_blob_or_null()?
            .map(id_from)
            .transpose()?;
        let ord: i64 = row.get(2)?;
        let kind = row.get_ref(3)?.as_str()?;
        let props = row.get_ref(4)?.as_str()?;
        let geometry = row.get_ref(5)?.as_blob_or_null()?;
        let node = decode_node(id, kind, props, geometry)?;
        by_parent.entry(parent).or_default().push((
            ord,
            Subtree {
                id,
                node,
                children: Vec::new(),
            },
        ));
        let ord = usize::try_from(ord).unwrap_or(usize::MAX);
        let row = SavedRow {
            version: 0,
            parent,
            ord,
        };
        if saved.insert(id, row).is_some() {
            return Err(FileError::Damaged(format!("{id} appears twice")));
        }
    }

    check_nesting(&saved)?;
    let groups = assemble(None, &mut by_parent);
    if let Some(orphan) = by_parent.values().flatten().next() {
        return Err(FileError::Damaged(format!(
            "{} is not reachable from the top level",
            orphan.1.id
        )));
    }
    Ok((groups, saved))
}

/// No row sits deeper than [`MAX_NESTING`], checked with a loop before `assemble` recurses
/// once per level. A loop of parents also fails here.
fn check_nesting(saved: &HashMap<Id, SavedRow>) -> Result<(), FileError> {
    for (&id, row) in saved {
        let mut level = 1;
        let mut parent = row.parent;
        while let Some(above) = parent {
            level += 1;
            if level > MAX_NESTING {
                return Err(FileError::Damaged(format!(
                    "{id} is nested more than {MAX_NESTING} levels deep, or in a loop"
                )));
            }
            parent = saved.get(&above).and_then(|row| row.parent);
        }
    }
    Ok(())
}

/// Builds the children of `parent` in `ord` order, taking them out of `by_parent`. Rows left
/// over afterwards are orphans or cycles.
fn assemble(
    parent: Option<Id>,
    by_parent: &mut HashMap<Option<Id>, Vec<(i64, Subtree)>>,
) -> Vec<Subtree> {
    let Some(mut children) = by_parent.remove(&parent) else {
        return Vec::new();
    };
    children.sort_by_key(|(ord, subtree)| (*ord, subtree.id));
    children
        .into_iter()
        .map(|(_, mut subtree)| {
            subtree.children = assemble(Some(subtree.id), by_parent);
            subtree
        })
        .collect()
}

fn decode_node(
    id: Id,
    kind: &str,
    props: &str,
    geometry: Option<&[u8]>,
) -> Result<Node, FileError> {
    let damaged = |what: String| FileError::Damaged(format!("{id}: {what}"));
    let mut node: Node = serde_json::from_str(props).map_err(|err| damaged(err.to_string()))?;
    let stored_kind = match &node {
        Node::Group(_) => "layer",
        Node::Object(object) => object.kind.name(),
    };
    if stored_kind != kind {
        return Err(damaged(format!("kind {kind} holds a {stored_kind}")));
    }
    if let Node::Object(Object {
        kind: ObjectKind::Grid(grid),
        ..
    }) = &node
        && let Some(problem) = grid.problem()
    {
        return Err(damaged(format!("an invalid Grid: {problem}")));
    }
    if let Node::Object(Object {
        kind: ObjectKind::Frame(frame),
        ..
    }) = &node
        && let Some(problem) = frame.problem()
    {
        return Err(damaged(format!("an invalid Frame: {problem}")));
    }
    if let Node::Object(Object {
        kind: ObjectKind::Windrose(windrose),
        ..
    }) = &node
        && let Some(problem) = windrose.problem()
    {
        return Err(damaged(format!("an invalid Windrose: {problem}")));
    }
    if let Node::Object(Object {
        kind: ObjectKind::ScaleBar(bar),
        ..
    }) = &node
        && let Some(problem) = bar.problem()
    {
        return Err(damaged(format!("an invalid Scale bar: {problem}")));
    }
    let slot = match &mut node {
        Node::Object(object) => object.kind.geometry_mut(),
        Node::Group(_) => None,
    };
    match (slot, geometry) {
        (Some(slot), Some(bytes)) => {
            *slot = blob::decode(bytes).map_err(|source| FileError::Outline { id, source })?;
        }
        (Some(_), None) => return Err(damaged("the outline is missing".into())),
        (None, Some(_)) => return Err(damaged(format!("a {kind} has no outline"))),
        (None, None) => {}
    }
    Ok(node)
}

fn id_bytes(id: Id) -> [u8; 16] {
    *id.as_uuid().as_bytes()
}

fn id_from(bytes: &[u8]) -> Result<Id, FileError> {
    Uuid::from_slice(bytes)
        .map(Id::from_uuid)
        .map_err(|_| FileError::Damaged("an id is not 16 bytes".into()))
}
