//! Align and distribute through the Session, as a CLI or MCP server would call them.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{Boxes, bounds, group, label, land, rect, run, session};
use starscript_core::{Command, Id, Membership, Rect};
use starscript_session::{Aligned, Alignment, Distribute, Session};

/// Three Landmasses of different sizes, all selected.
fn three() -> (Session, [Id; 3]) {
    let mut session = session(400, 300);
    let group = group(&mut session);
    let ids = [
        land(&mut session, group, rect(10.0, 20.0, 30.0, 10.0)),
        land(&mut session, group, rect(100.0, 60.0, 10.0, 40.0)),
        land(&mut session, group, rect(200.0, 5.0, 50.0, 20.0)),
    ];
    session.select(ids.to_vec());
    (session, ids)
}

fn moved() -> Aligned {
    Aligned {
        moved: true,
        held: Vec::new(),
    }
}

#[test]
fn each_alignment_lines_the_selection_up_on_the_box_around_it_in_one_undo_step() {
    // Left 10, right 250, top 5, bottom 100.
    for (align, axis, edge, want) in [
        (Alignment::Left, 0, 0.0, 10.0),
        (Alignment::Right, 0, 1.0, 250.0),
        (Alignment::Center, 0, 0.5, 130.0),
        (Alignment::Top, 1, 0.0, 5.0),
        (Alignment::Bottom, 1, 1.0, 100.0),
        (Alignment::Middle, 1, 0.5, 52.5),
    ] {
        let (mut session, ids) = three();
        let before: Vec<Rect> = ids.iter().map(|&id| bounds(&session, id)).collect();
        assert_eq!(
            session.align(align, &mut Boxes).unwrap(),
            moved(),
            "{align:?}"
        );
        for (n, &id) in ids.iter().enumerate() {
            let b = bounds(&session, id);
            let at = b.min[axis] + (b.max[axis] - b.min[axis]) * edge;
            assert!((at - want).abs() < 1e-9, "{align:?} {n}: {at}");
            // The other axis doesn't move.
            let other = 1 - axis;
            assert_eq!(b.min[other], before[n].min[other], "{align:?} {n}");
        }
        assert_eq!(session.undo_label(), Some(align.label()));
        session.undo().unwrap();
        for (n, &id) in ids.iter().enumerate() {
            assert_eq!(bounds(&session, id), before[n], "{align:?} undo {n}");
        }
    }
}

#[test]
fn distributing_makes_the_gaps_equal_and_keeps_the_ends() {
    let (mut session, ids) = three();
    assert!(
        session
            .distribute(Distribute::Horizontally, &mut Boxes)
            .unwrap()
            .moved
    );
    let boxes: Vec<Rect> = ids.iter().map(|&id| bounds(&session, id)).collect();
    assert_eq!(boxes[0].min[0], 10.0);
    assert_eq!(boxes[2].max[0], 250.0);
    let gap_a = boxes[1].min[0] - boxes[0].max[0];
    let gap_b = boxes[2].min[0] - boxes[1].max[0];
    assert!((gap_a - gap_b).abs() < 1e-9, "{gap_a} {gap_b}");
    assert!((gap_a - 75.0).abs() < 1e-9, "{gap_a}");
    assert_eq!(session.undo_label(), Some("Distribute Horizontally"));

    // Vertically, they go in order of where they are, not of the selection.
    assert!(
        session
            .distribute(Distribute::Vertically, &mut Boxes)
            .unwrap()
            .moved
    );
    let boxes: Vec<Rect> = ids.iter().map(|&id| bounds(&session, id)).collect();
    // Top to bottom: the third (5..25), the first, the second (..100).
    assert_eq!(boxes[2].min[1], 5.0);
    assert_eq!(boxes[1].max[1], 100.0);
    let gap_a = boxes[0].min[1] - boxes[2].max[1];
    let gap_b = boxes[1].min[1] - boxes[0].max[1];
    assert!((gap_a - gap_b).abs() < 1e-9, "{gap_a} {gap_b}");
}

#[test]
fn distributing_needs_three() {
    let (mut session, ids) = three();
    session.select(ids[..2].to_vec());
    assert!(!session.can_distribute());
    let steps = session.undo_len();
    assert_eq!(
        session
            .distribute(Distribute::Horizontally, &mut Boxes)
            .unwrap(),
        Aligned::default()
    );
    assert_eq!(session.undo_len(), steps);
    assert!(session.can_align());
}

#[test]
fn with_nothing_selected_there_is_nothing_to_align() {
    let (mut session, _) = three();
    session.select(Vec::new());
    assert!(!session.can_align());
    assert_eq!(
        session.align(Alignment::Left, &mut Boxes).unwrap(),
        Aligned::default()
    );
}

#[test]
fn a_lone_object_lines_up_on_the_canvas() {
    let (mut session, ids) = three();
    session.select(vec![ids[1]]);
    session.align(Alignment::Right, &mut Boxes).unwrap();
    assert_eq!(bounds(&session, ids[1]).max[0], 400.0);
    session.align(Alignment::Middle, &mut Boxes).unwrap();
    let b = bounds(&session, ids[1]);
    assert_eq!((b.min[1] + b.max[1]) / 2.0, 150.0);
}

#[test]
fn a_lone_object_on_an_art_board_lines_up_on_that_board() {
    let (mut session, ids) = three();
    let board = Id::new();
    run(
        &mut session,
        Command::CreateBoard {
            id: board,
            name: None,
            origin: [1000.0, 0.0],
            width: 100,
            height: 100,
            index: None,
        },
    );
    run(
        &mut session,
        Command::SetMembership {
            ids: vec![ids[0]],
            membership: Membership::Board(board),
        },
    );
    session.select(vec![ids[0]]);
    session.align(Alignment::Left, &mut Boxes).unwrap();
    assert_eq!(bounds(&session, ids[0]).min[0], 1000.0);
}

#[test]
fn a_label_lines_up_by_the_box_the_front_end_measures() {
    let mut session = session(400, 300);
    let group = group(&mut session);
    let island = land(&mut session, group, rect(50.0, 50.0, 40.0, 40.0));
    let name = label(&mut session, group, [200.0, 120.0]);
    session.select(vec![island, name]);
    session.align(Alignment::Top, &mut Boxes).unwrap();
    assert_eq!(bounds(&session, island).min[1], 50.0);
    assert_eq!(bounds(&session, name).min[1], 50.0);
    assert_eq!(session.undo_label(), Some("Align Top"));
}

#[test]
fn a_link_set_moves_as_one_unit() {
    let (mut session, [a, b, c]) = three();
    // The first two are linked: they align as one box, 10..110 across.
    session.select(vec![a, b]);
    assert!(session.link_selection().unwrap());
    session.select(vec![a, c]);
    let before_gap = bounds(&session, b).min[0] - bounds(&session, a).min[0];
    session.align(Alignment::Right, &mut Boxes).unwrap();
    assert_eq!(bounds(&session, b).max[0], 250.0);
    assert_eq!(bounds(&session, c).max[0], 250.0);
    let after_gap = bounds(&session, b).min[0] - bounds(&session, a).min[0];
    assert_eq!(before_gap, after_gap, "the Link set kept its shape");
}

#[test]
fn locked_and_pinned_objects_stay_put_and_are_listed() {
    let (mut session, [a, b, c]) = three();
    run(
        &mut session,
        Command::SetLocked {
            id: b,
            locked: true,
        },
    );
    run(
        &mut session,
        Command::SetMoveLocked {
            id: c,
            locked: true,
        },
    );
    session.select(vec![a, b, c]);
    let (b_before, c_before) = (bounds(&session, b), bounds(&session, c));
    // Every one is off the center line, 130.
    let aligned = session.align(Alignment::Center, &mut Boxes).unwrap();
    assert!(aligned.moved);
    assert_eq!(aligned.held, [b, c]);
    let moved = bounds(&session, a);
    assert_eq!((moved.min[0] + moved.max[0]) / 2.0, 130.0);
    assert_eq!(bounds(&session, b), b_before);
    assert_eq!(bounds(&session, c), c_before);
}

#[test]
fn the_span_runs_between_the_outermost_edges_not_the_end_units_own() {
    let mut session = session(400, 300);
    let group = group(&mut session);
    // Centers at 25, 60 and 100, but the middle one is wide and reaches 160, past the far
    // edge of the one whose center is last.
    let ids = [
        land(&mut session, group, rect(10.0, 0.0, 30.0, 10.0)),
        land(&mut session, group, rect(-40.0, 20.0, 200.0, 10.0)),
        land(&mut session, group, rect(90.0, 40.0, 20.0, 10.0)),
    ];
    session.select(ids.to_vec());
    session
        .distribute(Distribute::Horizontally, &mut Boxes)
        .unwrap();
    let boxes: Vec<Rect> = ids.iter().map(|&id| bounds(&session, id)).collect();
    assert_eq!(boxes[0].min[0], -40.0);
    assert_eq!(boxes[2].max[0], 160.0);
    // In center order the gaps are equal: here they are negative, as the units are wider
    // together than the span.
    let gap_a = boxes[1].min[0] - boxes[0].max[0];
    let gap_b = boxes[2].min[0] - boxes[1].max[0];
    assert!((gap_a - gap_b).abs() < 1e-9, "{gap_a} {gap_b}");
}

#[test]
fn aligning_is_refused_while_another_undo_step_is_open() {
    let (mut session, ids) = three();
    let before = bounds(&session, ids[1]);
    session.begin_step("Rename").unwrap();
    assert!(session.align(Alignment::Left, &mut Boxes).is_err());
    assert_eq!(bounds(&session, ids[1]), before);
}
