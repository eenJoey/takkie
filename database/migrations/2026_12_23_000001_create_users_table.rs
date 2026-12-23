use laravel::db::Transaction;

// Slaat over als de tabel al bestaat: zo werkt dit ook op de database van de PHP-app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_table("users").await? {
        return Ok(());
    }

    tx.schema()
        .create("users", |table| {
            table.id();
            table.string("name");
            table.string("email").unique();
            table.timestamp("email_verified_at").nullable();
            table.string("password").nullable();
            table.string("google_id").nullable().unique();
            table.string("avatar").nullable();
            table.foreign_id("current_household_id").nullable().references("households").null_on_delete();
            table.string("start_page").length(20).nullable();
            table.string("theme").length(30).nullable();
            table.remember_token();
            table.timestamps();
        })
        .await
}
