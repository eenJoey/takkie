use laravel::db::Transaction;

// Slaat over als de tabel al bestaat: zo werkt dit ook op de database van de PHP-app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_table("xp_events").await? {
        return Ok(());
    }

    tx.schema()
        .create("xp_events", |table| {
            table.id();
            table.foreign_id("household_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("hero_class").length(20);
            table.integer("amount").unsigned();
            table.string("source").length(20);
            table.foreign_id("task_completion_id").nullable().constrained().null_on_delete();
            table.foreign_id("recipe_id").nullable().constrained().null_on_delete();
            table.string("label").nullable();
            table.date("date").comment("Lokale datum (Europe/Amsterdam)");
            table.timestamp("created_at").nullable();

            table.index(["household_id", "user_id", "hero_class"]);
            table.index(["household_id", "user_id", "source", "date"]);
        })
        .await
}
