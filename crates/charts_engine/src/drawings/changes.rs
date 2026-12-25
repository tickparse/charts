//! Committed drawing changes for hosts that persist or synchronize drawings.
//!
//! Every committed edit passes through one recording point, so a change is reported there once.
//! Drags, placements and settings previews report nothing until they commit.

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

/// One committed change to one or more drawings.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize)]
pub struct DrawingChange {
    pub kind: DrawingChangeKind,
    pub source: DrawingChangeSource,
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
        self.note_drawing_selection();
        self.drawing_changes.drain(..).collect()
    }

    /// Queue what `command` did, at the revision it was recorded under.
    pub(super) fn note_drawing_changes(&mut self, command: &DrawingCommand) {
        let mut changed = Vec::new();
        describe(command, &mut changed);
        for (kind, ids) in changed {
            self.push_drawing_change(kind, ids);
        }
    }

    fn push_drawing_change(&mut self, kind: DrawingChangeKind, ids: Vec<DrawingId>) {
        if self.drawing_changes.len() == MAX_PENDING_DRAWING_CHANGES {
            self.drawing_changes.pop_front();
        }
        self.drawing_changes.push_back(DrawingChange {
            kind,
            source: self.drawing_change_source,
            revision: self.drawing_revision,
            ids,
        });
    }

    /// Queue the selection if it differs from the last one reported.
    fn note_drawing_selection(&mut self) {
        if self.selected_drawings == self.reported_drawing_selection {
            return;
        }
        self.reported_drawing_selection
            .clone_from(&self.selected_drawings);
        let ids = self.selected_drawings.clone();
        self.push_drawing_change(DrawingChangeKind::Selected, ids);
    }

    /// Run `edit` as input the engine handled, so the changes it commits are the user's.
    pub(crate) fn as_user_input<R>(&mut self, edit: impl FnOnce(&mut Self) -> R) -> R {
        // A selection the host changed since the last drain stays the host's.
        self.note_drawing_selection();
        let prior = std::mem::replace(&mut self.drawing_change_source, DrawingChangeSource::User);
        let result = edit(self);
        self.note_drawing_selection();
        self.drawing_change_source = prior;
        result
    }
}
