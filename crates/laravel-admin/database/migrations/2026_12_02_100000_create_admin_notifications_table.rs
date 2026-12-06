use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("admin_notifications", |table| {
            table.id();
            table.string("notifiable_id");
            table.json("data");
            table.timestamp("read_at").nullable();
            table.timestamps();
            table.index(["notifiable_id", "read_at"]);
        })
        .await
}
