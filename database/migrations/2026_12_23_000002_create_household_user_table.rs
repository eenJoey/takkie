use laravel::db::Transaction;

// Slaat over als de tabel al bestaat: zo werkt dit ook op de database van de PHP-app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_table("household_user").await? {
        return Ok(());
    }

    tx.schema()
        .create("household_user", |table| {
            table.id();
            table.foreign_id("household_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").index().constrained().cascade_on_delete();
            table.string("role").length(16).default("member");
            table.integer("points_balance").default(0);
            table.timestamp("joined_at");
            table.timestamps();

            table.unique(["household_id", "user_id"]);
        })
        .await
}
