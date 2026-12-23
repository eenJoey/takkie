use laravel::db::Transaction;

// Slaat over als de tabel al bestaat: zo werkt dit ook op de database van de PHP-app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_table("recipes").await? {
        return Ok(());
    }

    tx.schema()
        .create("recipes", |table| {
            table.id();
            table.foreign_id("household_id").constrained().cascade_on_delete();
            table.foreign_id("created_by").nullable().references("users").null_on_delete();
            table.foreign_id("source_recipe_id").nullable().references("recipes").null_on_delete();
            table.string("title");
            table.string("slug").unique();
            table.text("instructions").nullable();
            table.tiny_integer("servings").unsigned().nullable();
            table.string("visibility").length(16).default("private");
            table.timestamp("published_at").nullable();
            table.timestamp("content_changed_at").nullable();
            table.timestamp("copied_at").nullable();
            table.timestamp("source_synced_at").nullable();
            table.timestamps();

            table.index(["visibility", "published_at"]);
            table.full_text(["title", "instructions"]);
        })
        .await
}
