use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("admin_activity", |table| {
            table.id();
            table.string("actor_id").nullable();
            table.string("actor_name").nullable();
            table.big_integer("token_id").nullable();
            table.string("token_name").nullable();
            table.string("source");
            table.string("resource");
            table.string("record_key").nullable();
            table.string("operation");
            table.json("payload");
            table.timestamps();
            table.index(["resource", "record_key"]);
            table.index(["created_at"]);
        })
        .await
}
