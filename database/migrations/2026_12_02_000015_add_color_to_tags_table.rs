use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tags", |table| {
            table.string("color").length(7).nullable();
        })
        .await
}
