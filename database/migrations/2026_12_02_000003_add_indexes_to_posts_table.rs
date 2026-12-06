use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("posts", |table| {
            // Author counts, an author's posts, and `ON DELETE SET NULL` all look posts up by author.
            table.index(["author_id"]);
            // The default sort of the posts table.
            table.index(["created_at"]);
            // The status filter and the dashboard's counts read only these columns.
            table.index(["status"]);
            table.index(["featured"]);
        })
        .await
}
