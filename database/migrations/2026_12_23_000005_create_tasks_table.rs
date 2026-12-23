use laravel::db::Transaction;

// Slaat over als de tabel al bestaat: zo werkt dit ook op de database van de PHP-app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_table("tasks").await? {
        return Ok(());
    }

    tx.schema()
        .create("tasks", |table| {
            table.id();
            table.foreign_id("household_id").constrained().cascade_on_delete();
            table.foreign_id("list_id").references("lists").cascade_on_delete();
            table.foreign_id("list_category_id").nullable().references("list_categories").cascade_on_delete();
            table.string("title");
            table.text("description").nullable();
            table.integer("points").unsigned().default(0);
            table.string("hero_class").length(20).nullable();
            table.string("recurrence_type").length(16).default("once");
            table.small_integer("recurrence_interval").unsigned().default(1);
            table.date("due_date").nullable();
            table.foreign_id("assigned_to").nullable().index().references("users").null_on_delete();
            table.foreign_id("created_by").nullable().references("users").null_on_delete();
            table.timestamp("completed_at").nullable();
            table.foreign_id("completed_by").nullable().references("users").null_on_delete();
            table.timestamps();

            table.index(["household_id", "due_date"]);
            table.index(["list_id", "list_category_id"]);
        })
        .await
}
