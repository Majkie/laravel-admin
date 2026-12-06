use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("posts", |table| {
            table.foreign_id("author_id").nullable().references("authors").null_on_delete();
            table.string("status").default("draft");
            table.boolean("featured").default(false);
        })
        .await
}
