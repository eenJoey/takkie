use laravel::prelude::*;
use laravel::view::View;
use serde_json::{Value, json};

use crate::http::Member;
use crate::models::{MealPlanEntry, Task};
use crate::support::today;

#[laravel::query]
pub struct Day {
    #[default]
    dag: i32,
}

/// "Vandaag": taken per dag. Vandaag en eerder: alles tot en met die dag; later: herhalingen en wat te laat is.
pub async fn show(member: Member, Query(day): Query<Day>) -> laravel::Result<View> {
    let offset = day.dag.clamp(-3650, 3650);
    let today = today::date()?;
    let shown = today.checked_add(offset.days())?;
    let tasks_list = member.household.tasks_list().await?;

    let tasks = Task::query()
        .filter(Task::list_id.eq(tasks_list.id) & Task::completed_at.is_null() & Task::due_date.is_not_null())
        .order_by(Task::due_date)
        .order_by(Task::id)
        .get()
        .await?;
    let tasks: Vec<Value> = tasks
        .iter()
        .filter(|task| {
            if offset <= 0 {
                task.due_date.is_some_and(|due| due <= shown)
            } else {
                task.occurs_on(shown) || task.is_overdue(today)
            }
        })
        .map(|task| {
            json!({
                "id": task.id,
                "title": task.title,
                "points": task.points,
                "overdue": task.is_overdue(today),
                "due_label": task.due_label(),
                "class": super::tasks::class_json(task.hero_class),
            })
        })
        .collect();

    let meal = MealPlanEntry::query()
        .filter(MealPlanEntry::household_id.eq(member.household.id) & MealPlanEntry::date.eq(shown))
        .with(MealPlanEntry::recipe)
        .with(MealPlanEntry::cook)
        .first()
        .await?
        .map(|entry| meal_json(&entry));
    let label = match offset {
        0 => "Vandaag".to_owned(),
        1 => "Morgen".to_owned(),
        -1 => "Gisteren".to_owned(),
        _ => today::long_date(shown),
    };
    let greeting = match today::now()?.hour() {
        0..6 => "Goedenacht",
        6..12 => "Goedemorgen",
        12..18 => "Goedemiddag",
        _ => "Goedenavond",
    };

    Ok(view("today", data! { offset, label, greeting, tasks, meal }))
}

pub fn meal_json(entry: &MealPlanEntry) -> Value {
    let recipe = entry.recipe.as_ref();

    json!({
        "title": recipe.map_or(&entry.title, |recipe| &recipe.title),
        "slug": recipe.map(|recipe| &recipe.slug),
        "recipe_id": entry.recipe_id,
        "cook": entry.cook.as_ref().map(|cook| cook.card()),
    })
}
