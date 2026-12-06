use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("admin_access_tokens", |table| {
            table.string("panel").default("admin");
            table.index(["panel"]);
        })
        .await
}
