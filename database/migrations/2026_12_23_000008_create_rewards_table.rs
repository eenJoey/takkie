use laravel::db::Transaction;

// Slaat over als de tabel al bestaat: zo werkt dit ook op de database van de PHP-app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_table("rewards").await? {
        return Ok(());
    }

    tx.schema()
        .create("rewards", |table| {
            table.id();
            table.foreign_id("household_id").constrained().cascade_on_delete();
            table.string("title");
            table.text("description").nullable();
            table.integer("cost_points").unsigned();
            table.string("icon").length(16).nullable();
            table.foreign_id("created_by").nullable().references("users").null_on_delete();
            table.boolean("archived").default(false);
            table.timestamps();
        })
        .await
}
