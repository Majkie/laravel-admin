use laravel::db::{AnyTransaction, Driver};

/// The posts table searches `title` and `body` through a full-text index instead of `LIKE '%term%'`.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    match tx.driver() {
        // An external-content FTS5 table indexes the posts table's own rows (`rowid` is the post's id), kept in
        // sync by triggers. Updates only reindex when the searched columns change.
        Driver::Sqlite => {
            let statements = [
                "CREATE VIRTUAL TABLE posts_fts USING fts5(title, body, content='posts', content_rowid='id')",
                "INSERT INTO posts_fts (rowid, title, body) SELECT id, title, body FROM posts",
                "CREATE TRIGGER posts_fts_insert AFTER INSERT ON posts BEGIN
                    INSERT INTO posts_fts (rowid, title, body) VALUES (new.id, new.title, new.body);
                END",
                "CREATE TRIGGER posts_fts_delete AFTER DELETE ON posts BEGIN
                    INSERT INTO posts_fts (posts_fts, rowid, title, body) VALUES ('delete', old.id, old.title, old.body);
                END",
                "CREATE TRIGGER posts_fts_update AFTER UPDATE OF title, body ON posts BEGIN
                    INSERT INTO posts_fts (posts_fts, rowid, title, body) VALUES ('delete', old.id, old.title, old.body);
                    INSERT INTO posts_fts (rowid, title, body) VALUES (new.id, new.title, new.body);
                END",
            ];
            for statement in statements {
                tx.query(statement).statement().await?;
            }
            Ok(())
        }
        // PostgreSQL and MySQL index the columns themselves, which `FullTextSearch::columns` searches.
        Driver::Postgres | Driver::MySql | Driver::MariaDb => {
            tx.schema()
                .alter("posts", |table| {
                    table.full_text(["title", "body"]);
                })
                .await
        }
    }
}
