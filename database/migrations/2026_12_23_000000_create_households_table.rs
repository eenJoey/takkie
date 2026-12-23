use laravel::db::Transaction;

// Slaat over als de tabel al bestaat: zo werkt dit ook op de database van de PHP-app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_table("households").await? {
        return Ok(());
    }

    tx.schema()
        .create("households", |table| {
            table.id();
            table.string("name");
            table.timestamps();
        })
        .await
}
