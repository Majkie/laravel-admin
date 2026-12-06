use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("posts", |table| {
            table.integer("sort_order").default(0);
        })
        .await?;
    db::query!(tx, "UPDATE posts SET sort_order = id").update().await?;
    Ok(())
}
