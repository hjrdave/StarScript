//! The [`Command::compile`] helpers for the Commands of one Object kind each: Rivers, Paths,
//! Grids, Frames, Windroses, Scale bars and Labels with their Label styles.

use crate::map::Map;
use crate::op::Op;

use super::{Command, CommandError, frame, grid, label, path, river, scale_bar, windrose};

impl Command {
    /// [`Command::compile`] for the Commands that create or replace a River.
    pub(super) fn compile_river(&self, map: &Map) -> Result<Vec<Op>, CommandError> {
        match self {
            Command::CreateRiver {
                id,
                parent,
                index,
                river: new,
            } => river::create_river(map, *id, *parent, *index, new),
            Command::SetRiver { id, river: new } => river::set_river(map, *id, new),
            _ => unreachable!("compile passes only River Commands here"),
        }
    }

    /// [`Command::compile`] for the Path Commands.
    pub(super) fn compile_path(&self, map: &Map) -> Result<Vec<Op>, CommandError> {
        match self {
            Command::CreatePath {
                id,
                parent,
                index,
                path: new,
            } => path::create_path(map, *id, *parent, *index, new),
            Command::SetPath { id, path: new } => path::set_path(map, *id, new),
            Command::SetPathStyle { ids, style } => path::set_path_style(map, ids, style),
            _ => unreachable!("compile passes only Path Commands here"),
        }
    }

    /// [`Command::compile`] for the Grid Commands.
    pub(super) fn compile_grid(&self, map: &Map) -> Result<Vec<Op>, CommandError> {
        match self {
            Command::CreateGrid {
                id,
                parent,
                index,
                grid: new,
            } => grid::create_grid(map, *id, *parent, *index, new),
            Command::SetGrid { id, grid: new } => grid::set_grid(map, *id, new),
            _ => unreachable!("compile passes only Grid Commands here"),
        }
    }

    /// [`Command::compile`] for the Frame Commands.
    pub(super) fn compile_frame(&self, map: &Map) -> Result<Vec<Op>, CommandError> {
        match self {
            Command::CreateFrame {
                id,
                parent,
                index,
                board,
                frame: new,
            } => frame::create_frame(map, *id, *parent, *index, *board, new),
            Command::SetFrame { id, frame: new } => frame::set_frame(map, *id, new),
            _ => unreachable!("compile passes only Frame Commands here"),
        }
    }

    /// [`Command::compile`] for the Windrose Commands.
    pub(super) fn compile_windrose(&self, map: &Map) -> Result<Vec<Op>, CommandError> {
        match self {
            Command::CreateWindrose {
                id,
                parent,
                index,
                windrose: new,
            } => windrose::create_windrose(map, *id, *parent, *index, new),
            Command::SetWindrose { id, windrose: new } => windrose::set_windrose(map, *id, new),
            _ => unreachable!("compile passes only Windrose Commands here"),
        }
    }

    /// [`Command::compile`] for the Scale bar Commands.
    pub(super) fn compile_scale_bar(&self, map: &Map) -> Result<Vec<Op>, CommandError> {
        match self {
            Command::CreateScaleBar {
                id,
                parent,
                index,
                scale_bar: new,
            } => scale_bar::create_scale_bar(map, *id, *parent, *index, new),
            Command::SetScaleBar { id, scale_bar: new } => scale_bar::set_scale_bar(map, *id, new),
            _ => unreachable!("compile passes only Scale bar Commands here"),
        }
    }

    /// [`Command::compile`] for the Label and Label style Commands.
    pub(super) fn compile_label(&self, map: &Map) -> Result<Vec<Op>, CommandError> {
        match self {
            Command::CreateLabel {
                id,
                parent,
                index,
                label,
            } => label::create_label(map, *id, *parent, *index, label),
            Command::SetLabel { id, label } => label::set_label(map, *id, label),
            Command::SetLabelBaseline { id, baseline } => {
                label::set_label_baseline(map, *id, baseline)
            }
            Command::SetLabelBox { id, label_box } => label::set_label_box(map, *id, label_box),
            Command::CreateLabelStyle { style } => label::create_label_style(map, style),
            Command::RenameLabelStyle { id, name } => label::rename_label_style(map, *id, name),
            Command::SetLabelStyle { style } => label::set_label_style(map, style),
            Command::UpdateLabelStyle { id } => label::update_label_style(map, *id),
            Command::DeleteLabelStyle { id } => label::delete_label_style(map, *id),
            _ => unreachable!("compile passes only Label Commands here"),
        }
    }
}
