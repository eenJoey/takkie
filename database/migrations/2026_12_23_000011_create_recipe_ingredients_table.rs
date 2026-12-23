use laravel::db::Transaction;

// Slaat over als de tabel al bestaat: zo werkt dit ook op de database van de PHP-app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_table("recipe_ingredients").await? {
        return Ok(());
    }

    tx.schema()
        .create("recipe_ingredients", |table| {
            table.id();
            table.foreign_id("household_id").constrained().cascade_on_delete();
            table.foreign_id("recipe_id").constrained().cascade_on_delete();
            table.string("text").full_text();
            table.boolean("is_checked").default(false);
            table.timestamps();
        })
        .await
}
