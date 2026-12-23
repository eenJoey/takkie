use laravel::db::Transaction;

// Slaat over als de tabel al bestaat: zo werkt dit ook op de database van de PHP-app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_table("reward_redemptions").await? {
        return Ok(());
    }

    tx.schema()
        .create("reward_redemptions", |table| {
            table.id();
            table.foreign_id("household_id").constrained().cascade_on_delete();
            table.foreign_id("reward_id").constrained().cascade_on_delete();
            table.foreign_id("redeemed_by").references("users").cascade_on_delete();
            table.integer("points_spent").unsigned();
            table.timestamp("redeemed_at");

            table.index(["household_id", "redeemed_at"]);
        })
        .await
}
