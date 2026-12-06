use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("products", |table| {
            table.id();
            table.string("name").length(120);
            table.string("sku").unique();
            table.string("website").nullable();
            table.text("description").nullable();
            table.decimal("price", 10, 2);
            table.integer("stock");
            table.boolean("is_active").default(true);
            table.string("status").default("draft");
            table.date("released_on").nullable();
            table.timestamp("available_at").nullable();
            table.json("specs").nullable();
            table.string("color").nullable();
            table.string("photo_path").nullable();
            table.foreign_id("author_id").nullable();
            table.timestamps();
        })
        .await
}
