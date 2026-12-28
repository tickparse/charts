//! Committed drawing changes for hosts that persist or synchronize drawings.
//!
//! Every committed edit passes through one recording point, so a change is reported there once.
//! Drags, placements and settings previews report nothing until they commit.

use std::collections::{HashMap, HashSet};

use super::{Drawing, DrawingCommand, DrawingId};
use crate::ChartEngine;

/// Undrained changes kept for the host; the oldest are dropped past this bound, which a host
/// sees as a gap in `revision`.
const MAX_PENDING_DRAWING_CHANGES: usize = 1024;

/// What a committed change did to the drawings it names.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawingChangeKind {
    Created,
    /// Only the anchors (or an anchored text's screen position) changed.
    Moved,
    /// Anything else about a drawing changed, including its order.
    Edited,
    Deleted,
    /// The selection changed; `ids` is the whole selection, empty when cleared.
    Selected,
}

/// Who made a committed change.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawingChangeSource {
    /// A host call.
    #[default]
    Api,
    /// Pointer, keyboard or text-editor input the engine handled.
    User,
}

/// How a committed change came about.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawingChangeCause {
    Edit,
    Undo,
    Redo,
    /// A state or drawings-document restore.
    Import,
}

/// One committed change to one or more drawings.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize)]
pub struct DrawingChange {
    pub kind: DrawingChangeKind,
    pub source: DrawingChangeSource,
    pub cause: DrawingChangeCause,
    /// [`ChartEngine::drawing_revision`] after the change.
    pub revision: u64,
    pub ids: Vec<DrawingId>,
}

fn update_kind(before: &Drawing, after: &Drawing) -> DrawingChangeKind {
    let mut repositioned = before.clone();
    repositioned.points.clone_from(&after.points);
    repositioned.screen_x = after.screen_x;
    repositioned.screen_y = after.screen_y;
    repositioned.revision = after.revision;
    if repositioned == *after {
        DrawingChangeKind::Moved
    } else {
        DrawingChangeKind::Edited
    }
}

/// Adds `id` under `kind`, so a batch reports one change per kind.
fn collect(
    changed: &mut Vec<(DrawingChangeKind, Vec<DrawingId>)>,
    kind: DrawingChangeKind,
    id: DrawingId,
) {
    match changed.iter_mut().find(|(own, _)| *own == kind) {
        Some((_, ids)) => ids.push(id),
        None => changed.push((kind, vec![id])),
    }
}

fn describe(command: &DrawingCommand, changed: &mut Vec<(DrawingChangeKind, Vec<DrawingId>)>) {
    match command {
        DrawingCommand::Create { drawing, .. } => {
            collect(changed, DrawingChangeKind::Created, drawing.id);
        }
        DrawingCommand::Delete { drawing, .. } => {
            collect(changed, DrawingChangeKind::Deleted, drawing.id);
        }
        DrawingCommand::Update { before, after } => {
            collect(changed, update_kind(before, after), after.id);
        }
        DrawingCommand::Clear { drawings } => {
            for drawing in drawings {
                collect(changed, DrawingChangeKind::Deleted, drawing.id);
            }
        }
        DrawingCommand::Reorder { before, after } => {
            for (position, drawing) in after.iter().enumerate() {
                if before.get(position).is_none_or(|old| old.id != drawing.id) {
                    collect(changed, DrawingChangeKind::Edited, drawing.id);
                }
            }
        }
        DrawingCommand::BatchUpdate { before, after } => {
            // Both lists hold every drawing in the same order.
            for (old, new) in before.iter().zip(after) {
                if old != new {
                    collect(changed, update_kind(old, new), new.id);
                }
            }
        }
        DrawingCommand::Batch(commands) => {
            for command in commands {
                describe(command, changed);
            }
        }
    }
}

impl ChartEngine {
    /// Drain the committed drawing changes since the last call, oldest first.
    pub fn take_drawing_changes(&mut self) -> Vec<DrawingChange> {
        self.note_drawing_selection(DrawingChangeCause::Edit);
        self.drawing_changes.drain(..).collect()
    }

    /// Queue what `command` did, at the revision it was recorded under.
    pub(super) fn note_drawing_changes(&mut self, command: &DrawingCommand) {
        let mut changed = Vec::new();
        describe(command, &mut changed);
        for (kind, ids) in changed {
            self.push_drawing_change(kind, ids, DrawingChangeCause::Edit);
        }
    }

    /// Queue the net difference after `before` was replaced by the current drawings, by an
    /// undo, redo or import, followed by the selection it left. Call
    /// [`Self::note_drawing_selection`] with `Edit` before replacing, so an earlier selection
    /// is not attributed to `cause`.
    pub(crate) fn note_drawing_replacement(
        &mut self,
        before: &[Drawing],
        cause: DrawingChangeCause,
    ) {
        let previous = before
            .iter()
            .map(|drawing| (drawing.id, drawing))
            .collect::<HashMap<_, _>>();
        let current = self
            .drawings
            .iter()
            .map(|drawing| drawing.id)
            .collect::<HashSet<_>>();
        let mut changed = Vec::new();
        for drawing in before {
            if !current.contains(&drawing.id) {
                collect(&mut changed, DrawingChangeKind::Deleted, drawing.id);
            }
        }
        // Drawings present on both sides, in their old order, to find the reordered ones.
        let mut survivors = before
            .iter()
            .filter(|drawing| current.contains(&drawing.id));
        for drawing in &self.drawings {
            let Some(&old) = previous.get(&drawing.id) else {
                collect(&mut changed, DrawingChangeKind::Created, drawing.id);
                continue;
            };
            if survivors.next().is_some_and(|own| own.id != drawing.id) {
                collect(&mut changed, DrawingChangeKind::Edited, drawing.id);
                continue;
            }
            let mut old = old.clone();
            old.revision = drawing.revision;
            if old != *drawing {
                collect(&mut changed, update_kind(&old, drawing), drawing.id);
            }
        }
        for (kind, ids) in changed {
            self.push_drawing_change(kind, ids, cause);
        }
        self.note_drawing_selection(cause);
    }

    /// Commit drawings a pane removal or a returning pane moved: both revisions advance and the
    /// move is reported as an edit under `cause`. While an undo or redo step applies, the ids
    /// wait for the step, which reports them once under its own cause.
    pub(crate) fn note_drawing_panes_changed(
        &mut self,
        mut ids: Vec<DrawingId>,
        cause: DrawingChangeCause,
    ) {
        if !self.history.recording() {
            self.history.moved_drawings.append(&mut ids);
            return;
        }
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() {
            return;
        }
        self.drawing_revision = self.drawing_revision.wrapping_add(1);
        self.bump_drawing_sync_revision();
        self.push_drawing_change(DrawingChangeKind::Edited, ids, cause);
    }

    fn push_drawing_change(
        &mut self,
        kind: DrawingChangeKind,
        ids: Vec<DrawingId>,
        cause: DrawingChangeCause,
    ) {
        if self.drawing_changes.len() == MAX_PENDING_DRAWING_CHANGES {
            self.drawing_changes.pop_front();
        }
        self.drawing_changes.push_back(DrawingChange {
            kind,
            source: self.drawing_change_source,
            cause,
            revision: self.drawing_revision,
            ids,
        });
    }

    /// Queue the selection if it differs from the last one reported. An undo, redo or import
    /// first queues what is pending as an edit, then what it left selected under its own cause.
    pub(crate) fn note_drawing_selection(&mut self, cause: DrawingChangeCause) {
        if self.selected_drawings == self.reported_drawing_selection {
            return;
        }
        self.reported_drawing_selection
            .clone_from(&self.selected_drawings);
        let ids = self.selected_drawings.clone();
        self.push_drawing_change(DrawingChangeKind::Selected, ids, cause);
    }

    /// Run `edit` as input the engine handled, so the changes it commits are the user's.
    pub(crate) fn as_user_input<R>(&mut self, edit: impl FnOnce(&mut Self) -> R) -> R {
        // A selection the host changed since the last drain stays the host's.
        self.note_drawing_selection(DrawingChangeCause::Edit);
        let prior = std::mem::replace(&mut self.drawing_change_source, DrawingChangeSource::User);
        let result = edit(self);
        self.note_drawing_selection(DrawingChangeCause::Edit);
        self.drawing_change_source = prior;
        result
    }
}
