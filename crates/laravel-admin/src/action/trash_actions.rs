use super::{Action, Behavior, Builtin};

pub struct RestoreAction;

impl RestoreAction {
    pub fn make() -> Action {
        let mut action = Action::make("restore")
            .label("Restore")
            .icon("refresh")
            .color("green")
            .requires_confirmation();
        action.behavior = Behavior::Restore;
        action.builtin = Some(Builtin::Restore);
        action
    }
}

pub struct ForceDeleteAction;

impl ForceDeleteAction {
    pub fn make() -> Action {
        let mut action = Action::make("force_delete")
            .label("Delete permanently")
            .icon("trash")
            .color("red")
            .destructive();
        action.behavior = Behavior::ForceDelete;
        action.builtin = Some(Builtin::ForceDelete);
        action
    }
}

pub struct RestoreBulkAction;

impl RestoreBulkAction {
    pub fn make() -> Action {
        let mut action = Action::make("restore_bulk")
            .label("Restore selected")
            .icon("refresh")
            .color("green")
            .requires_confirmation();
        action.behavior = Behavior::Restore;
        action.builtin = Some(Builtin::RestoreBulk);
        action
    }
}

pub struct ForceDeleteBulkAction;

impl ForceDeleteBulkAction {
    pub fn make() -> Action {
        let mut action = Action::make("force_delete_bulk")
            .label("Delete selected permanently")
            .icon("trash")
            .color("red")
            .destructive();
        action.behavior = Behavior::ForceDelete;
        action.builtin = Some(Builtin::ForceDeleteBulk);
        action
    }
}
