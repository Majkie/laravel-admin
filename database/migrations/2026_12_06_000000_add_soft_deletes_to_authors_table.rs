use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("authors", |table| {
            table.soft_deletes();
            table.index(["deleted_at"]);
        })
        .await
}
