use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("admin_access_tokens", |table| {
            table.id();
            table.string("user_id");
            table.string("name");
            table.string("prefix");
            table.string("token_hash").unique();
            table.boolean("read_only").default(false);
            table.json("resources");
            table.timestamp("last_used_at").nullable();
            table.timestamp("expires_at").nullable();
            table.timestamps();
            table.index(["user_id"]);
        })
        .await
}
