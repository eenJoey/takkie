use laravel::db::Transaction;

// Slaat over als de tabel al bestaat: zo werkt dit ook op de database van de PHP-app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_table("meal_plan_entries").await? {
        return Ok(());
    }

    tx.schema()
        .create("meal_plan_entries", |table| {
            table.id();
            table.foreign_id("household_id").constrained().cascade_on_delete();
            table.date("date");
            table.foreign_id("recipe_id").nullable().constrained().null_on_delete();
            table.string("title");
            table.foreign_id("created_by").nullable().references("users").null_on_delete();
            table.timestamps();

            table.unique(["household_id", "date"]);
        })
        .await
}
