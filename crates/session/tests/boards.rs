//! Artboards through the Session.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{run, session};
use starscript_core::{Color, Command, Id};
use starscript_session::{BOARD_GAP, EditError, Session};

#[test]
fn a_new_board_is_the_canvas_size_to_the_right_and_one_undo_step() {
    let mut session = session(500, 400);
    let board = session.new_art_board().unwrap();
    let made = &session.map().board(board).unwrap().canvas;
    assert_eq!((made.width, made.height), (500, 400));
    assert_eq!(made.origin, [500.0 + BOARD_GAP, 0.0]);
    assert_eq!(session.undo_label(), Some("Add Artboard"));
    // The next one goes after it.
    let next = session.new_art_board().unwrap();
    let next = &session.map().board(next).unwrap().canvas;
    assert_eq!(next.origin[0], 500.0 + BOARD_GAP + 500.0 + BOARD_GAP);
    session.undo().unwrap();
    session.undo().unwrap();
    assert_eq!(session.map().boards().len(), 1);
}

#[test]
fn a_duplicate_keeps_size_and_background_but_not_objects() {
    let mut session = session(500, 400);
    let board = session.new_art_board().unwrap();
    let mut background = session
        .map()
        .board(board)
        .unwrap()
        .canvas
        .background
        .clone();
    background.water = Color::rgb(9, 9, 9);
    run(
        &mut session,
        Command::SetBoardBackground {
            id: board,
            background: background.clone(),
        },
    );
    let copy = session.duplicate_board(board).unwrap().expect("a copy");
    assert_eq!(
        session.map().board(copy).unwrap().canvas.background,
        background
    );
    assert_eq!(
        session.map().board_label(copy).as_deref(),
        Some("Artboard 1 copy")
    );
    assert_eq!(session.undo_label(), Some("Duplicate Artboard"));
    // Both Commands are one step.
    session.undo().unwrap();
    assert!(session.map().board(copy).is_none());
    assert!(session.map().board(board).is_some());
    assert_eq!(session.duplicate_board(Id::new()).unwrap(), None);
}

#[test]
fn deleting_the_canvas_is_refused_and_an_art_board_goes() {
    let mut session = session(500, 400);
    let canvas = session.map().primary_board();
    assert!(matches!(
        session.delete_board(canvas),
        Err(EditError::DeleteCanvas)
    ));
    assert_eq!(session.map().boards().len(), 1);
    let board = session.new_art_board().unwrap();
    session.delete_board(board).unwrap();
    assert_eq!(session.map().boards().len(), 1);
}

#[test]
fn making_a_board_the_canvas_is_one_undo_step() {
    let mut session = session(500, 400);
    let board = session.new_art_board().unwrap();
    assert!(session.make_canvas(board).unwrap());
    assert_eq!(session.map().primary_board(), board);
    assert_eq!(session.undo_label(), Some("Change Canvas"));
    assert!(
        !session.make_canvas(board).unwrap(),
        "it already is the Canvas"
    );
}

#[test]
fn renaming_trims_and_an_empty_name_goes_back_to_the_default() {
    let mut session = session(500, 400);
    let board = session.new_art_board().unwrap();
    session
        .rename_board(board, Some("  Harbour  ".into()))
        .unwrap();
    assert_eq!(session.map().board_label(board).as_deref(), Some("Harbour"));
    assert_eq!(session.undo_label(), Some("Rename Board"));
    session.rename_board(board, Some("   ".into())).unwrap();
    assert_eq!(
        session.map().board_label(board).as_deref(),
        Some("Artboard 1")
    );
    session.undo().unwrap();
    assert_eq!(session.map().board_label(board).as_deref(), Some("Harbour"));
}

#[test]
fn boards_move_up_and_down_but_not_past_the_ends() {
    let mut session = session(500, 400);
    let first = session.new_art_board().unwrap();
    let second = session.new_art_board().unwrap();
    let ids = |session: &Session| -> Vec<Id> {
        session
            .map()
            .boards()
            .iter()
            .map(|board| board.id)
            .collect()
    };
    let canvas = session.map().primary_board();
    assert_eq!(ids(&session), [canvas, first, second]);
    assert!(session.move_board(second, -1).unwrap());
    assert_eq!(ids(&session), [canvas, second, first]);
    assert!(session.move_board(canvas, 1).unwrap());
    assert_eq!(ids(&session), [second, canvas, first]);
    assert!(!session.move_board(second, -1).unwrap(), "already first");
    assert!(!session.move_board(first, 1).unwrap(), "already last");
    session.undo().unwrap();
    assert_eq!(ids(&session), [canvas, second, first]);
}
