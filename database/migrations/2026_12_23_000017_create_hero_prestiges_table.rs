use laravel::db::Transaction;

// Slaat over als de tabel al bestaat: zo werkt dit ook op de database van de PHP-app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_table("hero_prestiges").await? {
        return Ok(());
    }

    tx.schema()
        .create("hero_prestiges", |table| {
            table.id();
            table.foreign_id("household_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("hero_class").length(20);
            table.tiny_integer("prestige").unsigned().default(0);
            table.integer("xp_spent").unsigned().default(0);
            table.timestamps();

            table.unique(["household_id", "user_id", "hero_class"]);
        })
        .await
}
