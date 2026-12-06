use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("admin_imports", |table| {
            table.id();
            table.string("resource");
            table.string("user_id").nullable();
            table.string("status");
            table.string("file");
            table.string("file_name");
            table.json("options");
            table.big_integer("total").default(0);
            table.big_integer("processed").default(0);
            table.big_integer("created").default(0);
            table.big_integer("updated").default(0);
            table.big_integer("failed").default(0);
            table.string("failures_file").nullable();
            table.text("error").nullable();
            table.timestamps();
            table.index(["user_id"]);
        })
        .await?;
    tx.schema()
        .create("admin_import_failures", |table| {
            table.id();
            table.foreign_id("import_id").references("admin_imports").cascade_on_delete();
            table.big_integer("row_number");
            table.json("row");
            table.text("error");
            table.index(["import_id", "row_number"]);
        })
        .await
}
