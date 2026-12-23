use laravel::db::Transaction;

// Slaat over als de tabel al bestaat: zo werkt dit ook op de database van de PHP-app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_table("task_completions").await? {
        return Ok(());
    }

    tx.schema()
        .create("task_completions", |table| {
            table.id();
            table.foreign_id("household_id").constrained().cascade_on_delete();
            table.foreign_id("task_id").constrained().cascade_on_delete();
            table.foreign_id("completed_by").references("users").cascade_on_delete();
            table.integer("points_awarded").unsigned().default(0);
            table.timestamp("completed_at");

            table.index(["household_id", "completed_at"]);
        })
        .await
}
