use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use laravel::view::View;
use serde_json::{Value, json};

use crate::actions;
use crate::http::Member;
use crate::models::{HeroClass, HouseholdMember, RecurrenceType, Task};
use crate::support::flash::{Flash, refusal};
use crate::support::today;

const GROUPS: [(RecurrenceType, &str, &str); 4] = [
    (RecurrenceType::Daily, "Dagelijks", "☀️"),
    (RecurrenceType::Weekly, "Wekelijks", "📅"),
    (RecurrenceType::Monthly, "Maandelijks", "🗓️"),
    (RecurrenceType::Once, "Eenmalig", "📌"),
];

pub fn class_json(class: Option<HeroClass>) -> Option<Value> {
    class.map(|class| json!({ "value": class, "label": class.label(), "emoji": class.emoji() }))
}

pub async fn index(member: Member) -> laravel::Result<View> {
    let list = member.household.tasks_list().await?;
    let today = today::date()?;
    // afgeronde eenmalige taken blijven verborgen
    let mut tasks = Task::query()
        .filter(Task::list_id.eq(list.id) & Task::completed_at.is_null())
        .with(Task::assignee)
        .order_by(Task::id)
        .get()
        .await?;
    tasks.sort_by_key(|task| (task.recurrence_interval, task.due_date.unwrap_or(Date::MAX)));

    let groups: Vec<Value> = GROUPS
        .into_iter()
        .filter_map(|(kind, label, emoji)| {
            let items: Vec<Value> = tasks
                .iter()
                .filter(|task| task.recurrence_type == kind)
                .map(|task| {
                    json!({
                        "id": task.id,
                        "title": task.title,
                        "description": task.description,
                        "points": task.points,
                        "class": class_json(task.hero_class),
                        "overdue": task.is_overdue(today),
                        "due_label": task.due_label(),
                        "recurrence_label": task.recurrence_label(),
                        "assignee": task.assignee.as_ref().map(|user| &user.name),
                        "form": {
                            "id": task.id,
                            "title": task.title,
                            "description": task.description.as_deref().unwrap_or_default(),
                            "points": task.points,
                            "hero_class": task.hero_class.map_or(json!(""), |class| json!(class)),
                            "due_date": task.due_date.unwrap_or(today),
                            "recurrence_type": task.recurrence_type,
                            "recurrence_interval": task.recurrence_interval,
                            "assigned_to": task.assigned_to.map_or(String::new(), |id| id.to_string()),
                        },
                    })
                })
                .collect();

            (!items.is_empty()).then(|| json!({ "label": label, "emoji": emoji, "items": items }))
        })
        .collect();
    let mut members = member.household.members().await?;
    members.sort_by_key(|membership| membership.user.name.to_lowercase());
    let members: Vec<Value> = members
        .iter()
        .map(|m| json!({ "id": m.user_id, "name": m.user.name }))
        .collect();
    let classes: Vec<_> = HeroClass::ALL
        .into_iter()
        .map(|class| class_json(Some(class)))
        .collect();

    Ok(view("tasks", data! { groups, members, classes, today }))
}

#[laravel::input]
#[validate(authenticated)]
pub struct TaskForm {
    #[validate(required, max_length(120), label = "titel")]
    title: String,
    #[validate(max_length(2000), label = "beschrijving")]
    description: Option<String>,
    #[validate(required, max_value(100_000), label = "punten")]
    points: u32,
    #[validate(label = "klasse")]
    hero_class: Option<HeroClass>,
    #[validate(required, label = "datum")]
    due_date: Date,
    #[validate(required, label = "herhaling")]
    recurrence_type: RecurrenceType,
    #[validate(min_value(1), max_value(365), label = "interval")]
    recurrence_interval: Option<u16>,
    #[validate(label = "toegewezen aan")]
    assigned_to: Option<u64>,
}

impl TaskForm {
    fn interval(&self) -> u16 {
        if self.recurrence_type == RecurrenceType::Once {
            1
        } else {
            self.recurrence_interval.unwrap_or(1)
        }
    }

    async fn check_assignee(&self, member: &Member) -> laravel::Result<()> {
        if let Some(id) = self.assigned_to
            && HouseholdMember::of(id, member.household.id).await?.is_none()
        {
            invalid!(assigned_to => "Kies iemand uit je huishouden.");
        }

        Ok(())
    }
}

pub async fn store(member: Member, Valid(form): Valid<TaskForm>) -> laravel::Result<Redirect> {
    form.check_assignee(&member).await?;
    let interval = form.interval();
    let list = member.household.tasks_list().await?;
    create!(Task {
        household_id: member.household.id,
        list_id: list.id,
        title: form.title,
        description: form.description,
        points: form.points,
        hero_class: form.hero_class,
        due_date: Some(form.due_date),
        recurrence_type: form.recurrence_type,
        recurrence_interval: interval,
        assigned_to: form.assigned_to,
        created_by: Some(member.user.id),
    })
    .await?;

    Ok(Flash::success("Taak aangemaakt").back())
}

pub async fn update(
    member: Member,
    Params(id): Params<u64>,
    Valid(form): Valid<TaskForm>,
) -> laravel::Result<Redirect> {
    let mut task = find(&member, id).await?;
    form.check_assignee(&member).await?;
    let interval = form.interval();
    update!(task {
        title: form.title,
        description: form.description,
        points: form.points,
        hero_class: form.hero_class,
        due_date: Some(form.due_date),
        recurrence_type: form.recurrence_type,
        recurrence_interval: interval,
        assigned_to: form.assigned_to,
    })
    .await?;

    Ok(Flash::success("Taak bijgewerkt").back())
}

pub async fn destroy(member: Member, Params(id): Params<u64>) -> laravel::Result<Redirect> {
    find(&member, id).await?.delete().await?;

    Ok(Redirect::back())
}

pub async fn complete(member: Member, Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let task = find(&member, id).await?;

    match actions::complete_task(&member.user, task.id).await {
        Ok(done) => {
            let xp = done
                .xp
                .as_ref()
                .map(|gain| format!(" · {}", gain.toast()))
                .unwrap_or_default();
            Ok(Flash::success(format!("🎉 +{} punten!{xp}", done.points))
                .confetti()
                .celebrate_level(done.xp.as_ref())
                .back())
        }
        Err(error) => refusal(error),
    }
}

#[laravel::query]
pub struct Suggest {
    #[default]
    title: String,
}

/// Voorstel voor de klasse op basis van de titel.
pub async fn suggest_class(_: Member, Query(query): Query<Suggest>) -> Json<Value> {
    Json(json!({ "class": HeroClass::guess(&query.title) }))
}

async fn find(member: &Member, id: u64) -> laravel::Result<Task> {
    let list = member.household.tasks_list().await?;

    Task::first_where(Task::id.eq(id) & Task::list_id.eq(list.id))
        .await?
        .or_abort(404)
}
