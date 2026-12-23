use laravel::db::Transaction;

// Slaat over als de tabel al bestaat: zo werkt dit ook op de database van de PHP-app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_table("notification_settings").await? {
        return Ok(());
    }

    tx.schema()
        .create("notification_settings", |table| {
            table.id();
            table.foreign_id("user_id").unique().constrained().cascade_on_delete();
            table.boolean("enabled").default(true);
            table.json("times");
            table.string("timezone").length(64).default("Europe/Amsterdam");
            table.boolean("only_assigned").default(false);
            table.timestamps();
        })
        .await
}
