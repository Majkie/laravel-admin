use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("admin_ai_conversations", |table| {
            table.uuid("id").primary();
            table.string("panel");
            table.string("user_id");
            table.string("tenant").nullable();
            table.string("title");
            table.json("messages");
            table.string("provider");
            table.string("model");
            table.timestamps();
            table.index(["panel", "user_id", "updated_at"]);
        })
        .await
}
