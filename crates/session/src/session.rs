//! The Session: one Map open for editing, with its History, Selection and active Group.

use starscript_core::file::Recovered;
use starscript_core::{
    BrushSettings, Command, DefaultGroups, ExecuteError, ExportSettings, History, HistoryError, Id,
    Map, Node, Op, OpError, Selection,
};

use crate::new_object::Drafts;

/// One Map open for editing (ADR 0029). Every change to the Map is a Command run through the
/// Session's History (ADR 0004), so it can be undone. The Selection and the active Group are
/// kept here, not in the Map, and each Undo step records the Selection so undo and redo can
/// bring it back.
#[derive(Debug)]
pub struct Session {
    /// Read through [`Session::map`]. Only Commands change it, through `history`.
    map: Map,
    history: History,
    selection: Selection,
    /// The Group new Objects go into.
    active_group: Option<Id>,
    /// Where new Objects go while no Group is active, as the Map's template names them.
    pub default_groups: DefaultGroups,
    /// The Selection when the open Undo step began, while one is open: rolling the step back
    /// restores it.
    step: Option<Selection>,
    /// What a new Landmass, Lake or River gets while nothing is selected. Kept for the
    /// Session only: not in the Map, not saved, no Undo step.
    pub(crate) drafts: Drafts,
}

impl Session {
    /// A Session for `map`, with nothing selected and an empty History that records the Ops
    /// it applies for the Recovery journal ([`Session::take_applied`]).
    pub fn new(map: Map) -> Self {
        let mut history = History::default();
        history.set_recording(true);
        Self {
            map,
            history,
            selection: Vec::new(),
            active_group: None,
            default_groups: DefaultGroups::default(),
            step: None,
            drafts: Drafts::default(),
        }
    }

    /// The Map. Read-only: edits go through Commands.
    pub fn map(&self) -> &Map {
        &self.map
    }

    /// The Map, leaving the Session and its History behind: for a Map built with Commands that
    /// opens with no Undo steps, as a new Map does.
    pub fn into_map(self) -> Map {
        self.map
    }

    /// The Map for a test to build up with raw Ops. Not for production code (ADR 0004).
    #[cfg(any(test, feature = "test-support"))]
    pub fn map_mut(&mut self) -> &mut Map {
        &mut self.map
    }

    /// The Map's brush settings, which tool settings write outside Commands (ADR 0020). A
    /// change makes no Undo step and no journal entry.
    pub fn brush_settings_mut(&mut self) -> &mut BrushSettings {
        &mut self.map.brush_settings
    }

    /// The Map's export settings, which are written outside Commands (ADR 0011).
    pub fn export_settings_mut(&mut self) -> &mut ExportSettings {
        &mut self.map.export_settings
    }

    /// Applies a Recovery journal's Ops to the Map, all or nothing.
    pub fn replay(&mut self, recovered: Recovered) -> Result<(), OpError> {
        recovered.replay(&mut self.map)
    }

    /// Takes the Ops that committed steps, undo and redo applied since the last call, for the
    /// Recovery journal.
    pub fn take_applied(&mut self) -> Vec<Op> {
        self.history.take_applied()
    }

    /// The selected Groups and Objects, in the order they were picked.
    pub fn selection(&self) -> &[Id] {
        &self.selection
    }

    /// The Group new Objects go into, if any.
    pub fn active_group(&self) -> Option<Id> {
        self.active_group
    }

    /// Sets the Group new Objects go into, for a test.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_active_group(&mut self, group: Option<Id>) {
        self.active_group = group;
    }

    /// Replaces the Selection. The active Group follows it: a selected Group, or the Group
    /// holding a selected Object. An empty Selection leaves the active Group as it was.
    pub fn select(&mut self, ids: Selection) {
        self.selection = ids;
        if let Some(&last) = self.selection.last() {
            self.active_group = match self.map.node(last) {
                Some(Node::Group(_)) => Some(last),
                _ => self.map.parent(last),
            };
        }
    }

    /// Selects a recorded Selection, dropping what no longer exists (undo and redo can
    /// renumber nodes), and forgets an active Group that is gone.
    pub fn restore(&mut self, mut selection: Selection) {
        selection.retain(|&id| self.map.contains(id));
        self.select(selection);
        if self.active_group.is_some_and(|id| !self.map.contains(id)) {
            self.active_group = None;
        }
    }

    /// Runs `command` and selects `selection` afterwards. With no Undo step open it is a step
    /// of its own; inside an open step ([`Session::begin_step`]) it joins that step and
    /// `selection` is not used. A refused Command changes nothing.
    pub fn run(&mut self, command: &Command, selection: Selection) -> Result<(), ExecuteError> {
        if self.step.is_some() {
            return self.execute(command);
        }
        self.history
            .begin(command.label(), self.selection.clone())?;
        if let Err(err) = self.history.execute(&mut self.map, command) {
            // Rolling back fails only when no Undo step is open, and one was opened above.
            let _ = self.history.rollback(&mut self.map);
            return Err(err);
        }
        self.history.commit(selection.clone())?;
        self.restore(selection);
        Ok(())
    }

    /// Opens an Undo step named `label`: Commands run until [`Session::commit_step`] are
    /// undone and redone together. A tool opens one for a gesture, an agent for one action.
    pub fn begin_step(&mut self, label: &str) -> Result<(), HistoryError> {
        self.history.begin(label, self.selection.clone())?;
        self.step = Some(self.selection.clone());
        Ok(())
    }

    /// Runs `command` inside the open Undo step. A refused Command changes nothing and leaves
    /// the step open.
    pub fn execute(&mut self, command: &Command) -> Result<(), ExecuteError> {
        self.history.execute(&mut self.map, command)
    }

    /// Undoes everything the open Undo step has done so far, keeping it open.
    pub fn rewind_step(&mut self) -> Result<(), HistoryError> {
        self.history.rewind(&mut self.map)
    }

    /// Closes the open Undo step, recording the current Selection as the one redo restores.
    pub fn commit_step(&mut self) -> Result<(), HistoryError> {
        self.step = None;
        self.history.commit(self.selection.clone())
    }

    /// Closes the open Undo step by undoing it, and restores the Selection it began with.
    pub fn rollback_step(&mut self) -> Result<(), HistoryError> {
        let selection = self.step.take();
        self.history.rollback(&mut self.map)?;
        if let Some(selection) = selection {
            self.restore(selection);
        }
        Ok(())
    }

    /// Whether an Undo step is open.
    pub fn step_open(&self) -> bool {
        self.step.is_some()
    }

    /// Undoes the last Undo step and restores the Selection from before it. Returns whether
    /// there was one to undo.
    pub fn undo(&mut self) -> Result<bool, HistoryError> {
        let selection = self.history.undo(&mut self.map)?;
        Ok(selection.map(|selection| self.restore(selection)).is_some())
    }

    /// Redoes the last undone step and restores the Selection from after it. Returns whether
    /// there was one to redo.
    pub fn redo(&mut self) -> Result<bool, HistoryError> {
        let selection = self.history.redo(&mut self.map)?;
        Ok(selection.map(|selection| self.restore(selection)).is_some())
    }

    /// Whether there is a step to undo, and no Undo step is open.
    pub fn can_undo(&self) -> bool {
        self.step.is_none() && self.history.undo_len() > 0
    }

    /// Whether there is a step to redo, and no Undo step is open.
    pub fn can_redo(&self) -> bool {
        self.step.is_none() && self.history.redo_len() > 0
    }

    /// The name of the step undo would undo.
    pub fn undo_label(&self) -> Option<&str> {
        self.history.undo_label()
    }

    /// The name of the step redo would redo.
    pub fn redo_label(&self) -> Option<&str> {
        self.history.redo_label()
    }

    /// How many steps there are to undo.
    pub fn undo_len(&self) -> usize {
        self.history.undo_len()
    }

    /// How many steps there are to redo.
    pub fn redo_len(&self) -> usize {
        self.history.redo_len()
    }

    /// Every step in the undo history, oldest first, and how many of them are applied. The
    /// steps past that count are the ones undo moved over and redo can bring back.
    pub fn history_steps(&self) -> (Vec<String>, usize) {
        let steps = self
            .history
            .undo_labels()
            .chain(self.history.redo_labels())
            .map(str::to_owned)
            .collect();
        (steps, self.history.undo_len())
    }

    /// Folds the last Undo step into the one before it. Returns whether there were two.
    pub fn merge_last(&mut self) -> Result<bool, HistoryError> {
        self.history.merge_last()
    }
}
