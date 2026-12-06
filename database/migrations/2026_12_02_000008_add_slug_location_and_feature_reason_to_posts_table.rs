use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("posts", |table| {
            table.string("slug").nullable().unique();
            table.text("feature_reason").nullable();
            table.foreign_id("country_id").nullable().references("countries").null_on_delete();
            table.foreign_id("city_id").nullable().references("cities").null_on_delete();
        })
        .await
}
