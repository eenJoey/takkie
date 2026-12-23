use laravel::db::Transaction;

// Slaat over als de tabel al bestaat: zo werkt dit ook op de database van de PHP-app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_table("list_categories").await? {
        return Ok(());
    }

    tx.schema()
        .create("list_categories", |table| {
            table.id();
            table.foreign_id("household_id").constrained().cascade_on_delete();
            table.foreign_id("list_id").references("lists").cascade_on_delete();
            table.string("name");
            table.string("color").length(32);
            table.timestamps();
        })
        .await
}
