use laravel::db::Transaction;

// Slaat over als de kolom al bestaat: zo werkt dit ook op de database van de PHP-app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_column("meal_plan_entries", "cook_id").await? {
        return Ok(());
    }

    tx.schema()
        .alter("meal_plan_entries", |table| {
            table
                .foreign_id("cook_id")
                .nullable()
                .after("title")
                .references("users")
                .null_on_delete();
        })
        .await
}
