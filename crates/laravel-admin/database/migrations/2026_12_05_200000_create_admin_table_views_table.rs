use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("admin_table_views", |table| {
            table.id();
            table.string("user_id");
            table.string("table_key");
            table.string("name");
            table.json("state");
            table.boolean("is_default").default(false);
            table.timestamps();
            table.index(["user_id", "table_key"]);
        })
        .await
}
