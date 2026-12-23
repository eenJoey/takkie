use laravel::db::Transaction;

// Slaat over als de tabel al bestaat: zo werkt dit ook op de database van de PHP-app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_table("household_invites").await? {
        return Ok(());
    }

    tx.schema()
        .create("household_invites", |table| {
            table.id();
            table.foreign_id("household_id").constrained().cascade_on_delete();
            table.string("code").length(64).unique();
            table.string("email").nullable();
            table.foreign_id("created_by").references("users").cascade_on_delete();
            table.timestamp("expires_at");
            table.boolean("accepted").default(false);
            table.timestamps();
        })
        .await
}
