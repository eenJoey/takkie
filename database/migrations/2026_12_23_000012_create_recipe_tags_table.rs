use laravel::db::Transaction;

// Slaat over als de tabel al bestaat: zo werkt dit ook op de database van de PHP-app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_table("recipe_tags").await? {
        return Ok(());
    }

    tx.schema()
        .create("recipe_tags", |table| {
            table.id();
            table.foreign_id("household_id").constrained().cascade_on_delete();
            table.foreign_id("recipe_id").constrained().cascade_on_delete();
            table.string("name").length(50);
            table.string("slug").length(60).index();

            table.unique(["recipe_id", "slug"]);
        })
        .await
}
