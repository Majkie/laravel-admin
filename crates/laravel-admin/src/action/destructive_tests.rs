use super::*;

#[test]
fn destructive_is_an_explicit_flag_not_a_colour() {
    assert!(!Action::make("archive").color("red").info().destructive);
    assert!(Action::make("wipe").color("blue").destructive().info().destructive);
    assert!(Action::make("wipe").destructive().info().confirmation);
}

#[test]
fn built_in_removals_are_destructive() {
    assert!(DeleteAction::make().info().destructive);
    assert!(DeleteBulkAction::make().info().destructive);
    assert!(ForceDeleteAction::make().info().destructive);
    assert!(!RestoreAction::make().info().destructive);
    assert!(!ViewAction::make().info().destructive);
}

async fn icon_only(action: Action) -> bool {
    action
        .describe(Placement::Row, &RecordLabels::default(), None, &[], false)
        .await
        .unwrap()
        .icon_only
}

#[tokio::test]
async fn built_in_row_actions_are_icon_buttons_unless_labeled() {
    assert!(icon_only(ViewAction::make()).await);
    assert!(icon_only(EditAction::make()).await);
    assert!(icon_only(DeleteAction::make()).await);
    assert!(!icon_only(EditAction::make().labeled()).await);
    assert!(!icon_only(Action::make("publish").icon("send")).await);
    assert!(
        !icon_only(Action::make("publish").icon_button()).await,
        "no icon to show"
    );
}
