use laravel::console::{Console, command};

use crate::models::{HouseholdMember, ListType, NotificationSetting, Task, TodoList};
use crate::support::push::{self, PushMessage};

/// Stuur pushmeldingen voor openstaande huishoudtaken
#[command("reminders:send")]
async fn send_task_reminders(console: &mut Console) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let settings = NotificationSetting::query()
        .filter(NotificationSetting::enabled.eq(true))
        .get()
        .await?;
    let (mut matched, mut sent) = (0, 0);

    for setting in &settings {
        if !setting.matches_slot(now)? {
            continue;
        }
        matched += 1;
        if !push::can_receive(setting.user_id).await? {
            continue;
        }
        let tasks = open_tasks(setting, setting.local(now)?.date()).await?;
        let body = match tasks.as_slice() {
            [] => continue,
            [task] => task.title.clone(),
            [first, ..] => format!("{} taken staan open, o.a. {}", tasks.len(), first.title),
        };
        push::send(
            setting.user_id,
            &PushMessage {
                title: "Takkie — tijd voor taken ✓",
                body,
                tag: "takkie-reminder".to_owned(),
                url: "/dashboard".to_owned(),
                ttl: 3600,
                urgency: "normal",
            },
        )
        .await?;
        sent += 1;
    }

    console.info(format!(
        "Herinneringen verstuurd: {sent} (van {matched} gebruikers op een meldingsmoment)"
    ));

    Ok(())
}

async fn open_tasks(setting: &NotificationSetting, today: laravel::time::civil::Date) -> laravel::Result<Vec<Task>> {
    let households = HouseholdMember::query()
        .filter(HouseholdMember::user_id.eq(setting.user_id))
        .pluck(HouseholdMember::household_id)
        .await?;
    let lists = TodoList::query()
        .filter(TodoList::household_id.is_in(households) & TodoList::kind.eq(ListType::Tasks))
        .pluck(TodoList::id)
        .await?;
    let mut tasks = Task::query()
        .filter(Task::list_id.is_in(lists) & Task::completed_at.is_null() & Task::due_date.le(today))
        .order_by(Task::due_date)
        .order_by(Task::id)
        .get()
        .await?;
    if setting.only_assigned {
        tasks.retain(|task| task.assigned_to.is_none_or(|assignee| assignee == setting.user_id));
    }

    Ok(tasks)
}
