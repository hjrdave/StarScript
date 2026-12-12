//! Copy, Cut and Paste on a Session through its public API: the calls a CLI or MCP server
//! would make, with the payload text standing in for the system clipboard.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use starscript_core::{
    Canvas, Command, DistanceUnit, FontFace, Id, Label, LabelStyle, Map, Membership, Node,
    ObjectKind, Rect, Scale, Stamp,
};
use starscript_session::{Clipboard, PasteError, Session};

const FALLBACK: &str = "Noto Serif";

fn session() -> Session {
    Session::new(Map::new(Canvas::new(
        100,
        100,
        Scale::new(1.0, DistanceUnit::Miles),
    )))
}

fn add_group(session: &mut Session) -> Id {
    let id = Id::new();
    session
        .run(
            &Command::CreateEmptyGroup {
                id,
                parent: None,
                index: None,
                name: "Trees".to_owned(),
            },
            vec![id],
        )
        .unwrap();
    id
}

fn add_stamp(session: &mut Session, group: Id, x: f64, y: f64) -> Id {
    let id = Id::new();
    session
        .run(
            &Command::CreateStamp {
                id,
                parent: Some(group),
                index: None,
                stamp: Box::new(Stamp::new("pack/asset".parse().unwrap(), [x, y])),
            },
            Vec::new(),
        )
        .unwrap();
    id
}

fn add_label(session: &mut Session, group: Id, mut label: Label) -> Id {
    label.text = "Hello".into();
    let id = Id::new();
    session
        .run(
            &Command::CreateLabel {
                id,
                parent: Some(group),
                index: None,
                label: Box::new(label),
            },
            Vec::new(),
        )
        .unwrap();
    id
}

fn object_kind(session: &Session, id: Id) -> &ObjectKind {
    match session.map().node(id) {
        Some(Node::Object(object)) => &object.kind,
        _ => panic!("not an Object"),
    }
}

fn stamp_position(session: &Session, id: Id) -> [f64; 2] {
    match object_kind(session, id) {
        ObjectKind::Stamp(stamp) => stamp.position,
        _ => panic!("not a Stamp"),
    }
}

fn label_of(session: &Session, id: Id) -> Label {
    match object_kind(session, id) {
        ObjectKind::Label(label) => (**label).clone(),
        _ => panic!("not a Label"),
    }
}

fn membership(session: &Session, id: Id) -> Membership {
    match session.map().node(id) {
        Some(Node::Object(object)) => object.membership,
        _ => panic!("not an Object"),
    }
}

fn no_fonts(_: &str) -> bool {
    false
}

fn paste(session: &mut Session, clipboard: &Clipboard, at: [f64; 2]) -> Vec<Id> {
    session
        .paste(clipboard.clone(), at, no_fonts, FALLBACK)
        .unwrap()
}

/// Copies `ids` out of `from` as text, and reads it back into a second Map with one Group.
fn copy_into_another_map(from: &mut Session, ids: Vec<Id>) -> (Session, Clipboard, Id) {
    from.select(ids);
    let text = from.copy_selection(|_| None).unwrap().to_text();
    let mut to = session();
    let group = add_group(&mut to);
    (to, Clipboard::from_text(&text).unwrap(), group)
}

#[test]
fn copying_the_selection_takes_the_branches_and_the_middle_of_their_objects() {
    let mut session = session();
    let group = add_group(&mut session);
    let a = add_stamp(&mut session, group, 10.0, 10.0);
    let b = add_stamp(&mut session, group, 30.0, 20.0);
    session.select(vec![b, a]);

    let clipboard = session.copy_selection(|_| None).unwrap();
    // Stacking order, whatever order they were picked in.
    let ids: Vec<Id> = clipboard.subtrees.iter().map(|s| s.id).collect();
    assert_eq!(ids, [a, b]);
    assert_eq!(clipboard.center, Some([20.0, 15.0]));
    assert!(clipboard.has_objects);
    // Copying is no edit.
    assert_eq!(session.map().children(Some(group)).len(), 2);
    assert_eq!(session.undo_len(), 3);
}

#[test]
fn a_front_end_can_give_the_boxes_it_draws_objects_in() {
    let mut session = session();
    let group = add_group(&mut session);
    let a = add_stamp(&mut session, group, 10.0, 10.0);
    session.select(vec![a]);
    let clipboard = session
        .copy_selection(|id| {
            (id == a).then_some(Rect {
                min: [0.0, 0.0],
                max: [40.0, 60.0],
            })
        })
        .unwrap();
    assert_eq!(clipboard.center, Some([20.0, 30.0]));
}

#[test]
fn a_selected_branch_inside_another_is_copied_once() {
    let mut session = session();
    let group = add_group(&mut session);
    let a = add_stamp(&mut session, group, 10.0, 10.0);
    session.select(vec![group, a]);
    assert_eq!(session.selected_roots(), [group]);
    let clipboard = session.copy_selection(|_| None).unwrap();
    assert_eq!(clipboard.subtrees.len(), 1);
    assert_eq!(clipboard.subtrees[0].children.len(), 1);
}

#[test]
fn nothing_selected_copies_and_cuts_nothing() {
    let mut session = session();
    add_group(&mut session);
    session.select(Vec::new());
    assert!(session.copy_selection(|_| None).is_none());
    assert!(session.cut_selection(|_| None).is_none());
}

#[test]
fn a_paste_puts_the_middle_of_the_copied_objects_under_the_point_in_one_undo_step() {
    let mut session = session();
    let group = add_group(&mut session);
    let a = add_stamp(&mut session, group, 10.0, 10.0);
    let b = add_stamp(&mut session, group, 30.0, 20.0);
    session.select(vec![a, b]);
    let clipboard = session.copy_selection(|_| None).unwrap();

    let pasted = paste(&mut session, &clipboard, [100.0, 200.0]);
    assert_eq!(pasted.len(), 2);
    assert_eq!(stamp_position(&session, pasted[0]), [90.0, 195.0]);
    assert_eq!(stamp_position(&session, pasted[1]), [110.0, 205.0]);
    assert_eq!(session.selection(), &pasted[..]);
    assert_eq!(stamp_position(&session, a), [10.0, 10.0]);
    assert_eq!(session.undo_label(), Some("Paste"));

    session.undo().unwrap();
    assert_eq!(session.map().children(Some(group)), &[a, b]);
    assert_eq!(session.selection(), [a, b]);
    session.redo().unwrap();
    assert_eq!(session.selection(), &pasted[..]);
}

#[test]
fn a_paste_joins_the_board_under_the_paste_point() {
    let mut session = session();
    let board = Id::new();
    session
        .run(
            &Command::CreateBoard {
                id: board,
                name: None,
                origin: [300.0, 0.0],
                width: 100,
                height: 100,
                index: None,
            },
            Vec::new(),
        )
        .unwrap();
    let group = add_group(&mut session);
    let a = add_stamp(&mut session, group, 10.0, 10.0);
    session.select(vec![a]);
    let clipboard = session.copy_selection(|_| None).unwrap();

    let on_board = paste(&mut session, &clipboard, [350.0, 50.0]);
    assert_eq!(membership(&session, on_board[0]), Membership::Board(board));
    assert_eq!(session.undo_label(), Some("Paste"));
    session.undo().unwrap();
    assert!(!session.map().contains(on_board[0]), "one undo removes it");

    let on_canvas = paste(&mut session, &clipboard, [20.0, 20.0]);
    assert_eq!(membership(&session, on_canvas[0]), Membership::Canvas);
    let off = paste(&mut session, &clipboard, [200.0, 50.0]);
    assert_eq!(membership(&session, off[0]), Membership::OffCanvas);
    assert_eq!(membership(&session, a), Membership::Canvas);
}

#[test]
fn pasted_groups_go_above_the_selected_group_and_keep_their_structure() {
    let mut session = session();
    let first = add_group(&mut session);
    let stamp = add_stamp(&mut session, first, 5.0, 5.0);
    let second = add_group(&mut session);
    session.select(vec![first]);
    let clipboard = session.copy_selection(|_| None).unwrap();
    assert!(!clipboard.has_objects);

    let pasted = paste(&mut session, &clipboard, [0.0, 0.0]);
    assert_eq!(session.map().children(None), &[first, pasted[0], second]);
    assert_eq!(session.map().children(Some(pasted[0])).len(), 1);
    assert_ne!(session.map().children(Some(pasted[0])), &[stamp]);

    // With nothing selected a paste lands on top.
    session.select(Vec::new());
    let top = paste(&mut session, &clipboard, [0.0, 0.0]);
    assert_eq!(session.map().children(None).last(), Some(&top[0]));
}

#[test]
fn pasted_objects_go_into_the_group_of_the_selected_object() {
    let mut session = session();
    let group = add_group(&mut session);
    let a = add_stamp(&mut session, group, 1.0, 1.0);
    session.select(vec![a]);
    let clipboard = session.copy_selection(|_| None).unwrap();
    let pasted = paste(&mut session, &clipboard, [1.0, 1.0]);
    assert_eq!(session.map().parent(pasted[0]), Some(group));
    assert_eq!(session.map().children(Some(group)).len(), 2);
}

#[test]
fn cut_removes_the_originals_in_one_step_and_keeps_locked_branches() {
    let mut session = session();
    let open = add_group(&mut session);
    let locked = add_group(&mut session);
    session
        .run(
            &Command::SetLocked {
                id: locked,
                locked: true,
            },
            Vec::new(),
        )
        .unwrap();
    session.select(vec![open, locked]);

    let cut = session.cut_selection(|_| None).unwrap();
    assert!(cut.kept_locked);
    assert!(matches!(cut.removed, Some(Ok(()))));
    assert_eq!(session.map().children(None), &[locked]);
    assert_eq!(session.undo_label(), Some("Delete"));
    // Both were copied, the locked one with its lock.
    assert_eq!(cut.clipboard.subtrees.len(), 2);

    session.undo().unwrap();
    assert_eq!(session.map().children(None), &[open, locked]);
}

#[test]
fn cutting_only_locked_branches_removes_nothing() {
    let mut session = session();
    let locked = add_group(&mut session);
    session
        .run(
            &Command::SetLocked {
                id: locked,
                locked: true,
            },
            vec![locked],
        )
        .unwrap();
    let steps = session.undo_len();
    let cut = session.cut_selection(|_| None).unwrap();
    assert!(cut.kept_locked);
    assert!(cut.removed.is_none());
    assert_eq!(session.undo_len(), steps);
}

#[test]
fn a_copy_round_trips_through_text_into_another_map() {
    let mut from = session();
    let group = add_group(&mut from);
    let a = add_stamp(&mut from, group, 10.0, 10.0);
    let label = add_label(&mut from, group, Label::default());
    let (mut to, clipboard, target) = copy_into_another_map(&mut from, vec![a, label]);

    let gaps = to.paste_gaps(&clipboard, |_| true, no_fonts);
    assert!(gaps.is_empty());
    let pasted = paste(&mut to, &clipboard, [5.0, 5.0]);
    assert_eq!(to.map().children(Some(target)), &pasted[..]);
    assert_eq!(label_of(&to, pasted[1]).text, "Hello");
    assert_eq!(to.undo_label(), Some("Paste"));
    to.undo().unwrap();
    assert!(to.map().children(Some(target)).is_empty());
}

#[test]
fn a_label_style_the_other_map_lacks_falls_back_to_its_default() {
    let mut from = session();
    let group = add_group(&mut from);
    let style = Id::new();
    from.run(
        &Command::CreateLabelStyle {
            style: LabelStyle::new(style, "Realm"),
        },
        Vec::new(),
    )
    .unwrap();
    let label = add_label(
        &mut from,
        group,
        Label {
            style,
            size: Some(33.0),
            ..Label::default()
        },
    );
    let (mut to, clipboard, _) = copy_into_another_map(&mut from, vec![label]);
    assert_eq!(
        to.paste_gaps(&clipboard, |_| true, no_fonts).label_styles,
        1
    );

    let pasted = paste(&mut to, &clipboard, [0.0, 0.0]);
    let label = label_of(&to, pasted[0]);
    assert_eq!(label.style, LabelStyle::DEFAULT_ID);
    assert_eq!(label.size, Some(33.0));
    assert_eq!(to.map().label_styles().iter().count(), 1);
}

#[test]
fn a_font_the_other_map_cannot_draw_gets_the_fallback_family() {
    let mut from = session();
    let group = add_group(&mut from);
    let papyrus = Label {
        font: Some(FontFace {
            family: "Papyrus".into(),
            ..Default::default()
        }),
        ..Label::default()
    };
    let label = add_label(&mut from, group, papyrus);
    let (mut to, clipboard, _) = copy_into_another_map(&mut from, vec![label]);
    assert_eq!(
        to.paste_gaps(&clipboard, |_| true, no_fonts).fonts,
        vec!["Papyrus".to_owned()]
    );
    // A family the front end bundles is no gap and keeps its name.
    assert!(
        to.paste_gaps(&clipboard, |_| true, |family| family == "Papyrus")
            .is_empty()
    );

    let pasted = paste(&mut to, &clipboard, [0.0, 0.0]);
    assert_eq!(label_of(&to, pasted[0]).font.unwrap().family, FALLBACK);
}

#[test]
fn a_missing_asset_is_a_gap_and_its_stamp_pastes_anyway() {
    let mut from = session();
    let group = add_group(&mut from);
    let stamp = add_stamp(&mut from, group, 1.0, 1.0);
    let (mut to, clipboard, target) = copy_into_another_map(&mut from, vec![stamp]);
    let gaps = to.paste_gaps(&clipboard, |_| false, no_fonts);
    assert_eq!(gaps.assets, vec!["pack/asset".parse().unwrap()]);
    // Asking is no edit.
    assert!(to.map().children(Some(target)).is_empty());
    let pasted = paste(&mut to, &clipboard, [0.0, 0.0]);
    assert_eq!(to.map().parent(pasted[0]), Some(target));
}

#[test]
fn a_paste_while_an_undo_step_is_open_is_refused_and_changes_nothing() {
    let mut session = session();
    let group = add_group(&mut session);
    let a = add_stamp(&mut session, group, 1.0, 1.0);
    session.select(vec![a]);
    let clipboard = session.copy_selection(|_| None).unwrap();
    session.begin_step("Drag").unwrap();
    let result = session.paste(clipboard, [0.0, 0.0], no_fonts, FALLBACK);
    assert!(matches!(result, Err(PasteError::History(_))));
    session.commit_step().unwrap();
    assert_eq!(session.map().children(Some(group)), &[a]);
}
