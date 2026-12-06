use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("teams", |table| {
            table.string("domain").nullable().unique();
        })
        .await
}
