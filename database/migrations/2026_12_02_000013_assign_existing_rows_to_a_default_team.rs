use laravel::db::{self, AnyTransaction};

/// Data that existed before teams stays visible: it moves into one "Default" team that every existing
/// user belongs to. A database without data gets no team.
pub async fn migrate(_tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    let mut rows = 0;
    for table in ["users", "posts", "authors", "tags"] {
        rows += db::table(table).count().await?;
    }
    if rows == 0 {
        return Ok(());
    }

    db::query!("INSERT INTO teams (name, slug, created_at, updated_at) VALUES ('Default', 'default', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)")
        .statement()
        .await?;
    let team = db::query!("SELECT id FROM teams WHERE slug = 'default'")
        .scalar::<i64>()
        .await?
        .unwrap_or_default();
    db::query!("INSERT INTO team_user (team_id, user_id) SELECT {team}, id FROM users")
        .statement()
        .await?;
    db::query!("UPDATE posts SET team_id = {team} WHERE team_id IS NULL").statement().await?;
    db::query!("UPDATE authors SET team_id = {team} WHERE team_id IS NULL").statement().await?;
    db::query!("UPDATE tags SET team_id = {team} WHERE team_id IS NULL").statement().await?;
    Ok(())
}
