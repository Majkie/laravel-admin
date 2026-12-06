use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("admin_table_views", |table| {
            table.string("tenant").nullable();
            table.index(["tenant"]);
        })
        .await
}
