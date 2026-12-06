use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("teams", |table| {
            table.id();
            table.string("name");
            table.string("slug").unique();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("team_user", |table| {
            table.foreign_id("team_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();

            table.unique(["team_id", "user_id"]);
            table.index(["user_id"]);
        })
        .await
}
