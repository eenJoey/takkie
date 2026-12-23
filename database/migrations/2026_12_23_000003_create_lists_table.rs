use laravel::db::Transaction;

// Slaat over als de tabel al bestaat: zo werkt dit ook op de database van de PHP-app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_table("lists").await? {
        return Ok(());
    }

    tx.schema()
        .create("lists", |table| {
            table.id();
            table.foreign_id("household_id").constrained().cascade_on_delete();
            table.string("name");
            table.string("type").length(16).default("checklist");
            table.foreign_id("created_by").nullable().references("users").null_on_delete();
            table.timestamps();

            table.index(["household_id", "created_at"]);
        })
        .await
}
