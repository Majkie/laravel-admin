use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // Nullable, so the rows that exist now can be given a team by the next migration.
    tx.schema()
        .alter("authors", |table| {
            table.foreign_id("team_id").nullable().references("teams").cascade_on_delete();
            table.index(["team_id"]);
        })
        .await
}
