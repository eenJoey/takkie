use laravel::db::Transaction;

// Slaat over als de tabel al bestaat: zo werkt dit ook op de database van de PHP-app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_table("push_subscriptions").await? {
        return Ok(());
    }

    tx.schema()
        .create("push_subscriptions", |table| {
            table.id();
            table.morphs("subscribable");
            table.string("endpoint").length(500).charset("ascii").unique();
            table.string("public_key").nullable();
            table.string("auth_token").nullable();
            table.string("content_encoding").nullable();
            table.timestamps();
        })
        .await
}
