use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::view::View;
use serde_json::{Value, json};

use super::Search;
use crate::http::Member;
use crate::models::{CategoryColor, ListCategory, ListType, Task, TodoList};
use crate::support::text::{limit, split_items};

/// Alleen checklists; "Huishoudtaken" heeft een eigen pagina.
pub async fn index(member: Member, Query(search): Query<Search>) -> laravel::Result<View> {
    let mut query = TodoList::query()
        .filter(TodoList::household_id.eq(member.household.id) & TodoList::kind.eq(ListType::Checklist));
    if !search.q.is_empty() {
        query = query.filter(TodoList::name.contains(&search.q));
    }
    let lists = query
        .order_by(TodoList::created_at.desc())
        .order_by(TodoList::id.desc())
        .get()
        .await?;
    let categories = ListCategory::query()
        .filter(ListCategory::household_id.eq(member.household.id))
        .pluck(ListCategory::list_id)
        .await?;
    let lists: Vec<Value> = lists
        .iter()
        .map(|list| {
            let count = categories.iter().filter(|id| **id == list.id).count();
            json!({ "id": list.id, "name": list.name, "categories": count })
        })
        .collect();

    Ok(view("lists.index", data! { lists, q => search.q }))
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreList {
    #[validate(required, max_length(255), label = "naam")]
    name: String,
}

pub async fn store(member: Member, Valid(form): Valid<StoreList>) -> laravel::Result<Redirect> {
    let list = create!(TodoList {
        household_id: member.household.id,
        name: &form.name,
        kind: ListType::Checklist,
        created_by: Some(member.user.id),
    })
    .await?;
    // een nieuwe lijst krijgt direct een categorie met dezelfde naam
    add_category(&list, &form.name).await?;

    Ok(Redirect::to(format!("/lists/{}", list.id)))
}

pub async fn destroy(member: Member, Params(id): Params<u64>) -> laravel::Result<Redirect> {
    checklist(&member, id).await?.delete().await?;

    Ok(Redirect::back())
}

pub async fn show(member: Member, Params(id): Params<u64>) -> laravel::Result<Response> {
    let list = TodoList::first_where(TodoList::id.eq(id) & TodoList::household_id.eq(member.household.id))
        .await?
        .or_abort(404)?;
    if !list.is_checklist() {
        return Ok(Redirect::to("/taken").into_response());
    }
    let categories = ListCategory::query()
        .filter(ListCategory::list_id.eq(list.id))
        .order_by(ListCategory::created_at)
        .order_by(ListCategory::id)
        .get()
        .await?;
    let tasks = Task::query()
        .filter(Task::list_id.eq(list.id))
        .with(Task::completer)
        .order_by(Task::created_at)
        .order_by(Task::id)
        .get()
        .await?;
    let a_minute_ago = laravel::now().timestamp().as_second() - 60;

    let categories: Vec<Value> = categories
        .iter()
        .map(|category| {
            let items: Vec<&Task> = tasks
                .iter()
                .filter(|t| t.list_category_id == Some(category.id))
                .collect();
            json!({
                "id": category.id,
                "name": category.name,
                "color": category.color,
                "open": items.iter().filter(|task| !task.is_completed()).count(),
                "items": items.iter().map(|task| {
                    let completer = task.completer.as_ref().filter(|_| task.is_completed());
                    // net afgevinkt door iemand anders: even opvallen, zodat je het niet dubbel koopt
                    let just_now = completer.is_some_and(|user| user.id != member.user.id)
                        && task.completed_at.is_some_and(|at| at.as_second() > a_minute_ago);
                    json!({
                        "id": task.id,
                        "title": task.title,
                        "done": task.is_completed(),
                        "completer": completer.map(|user| user.card()),
                        "just_now": just_now,
                    })
                }).collect::<Vec<_>>(),
            })
        })
        .collect();

    Ok(view(
        "lists.show",
        data! { list => json!({ "id": list.id, "name": list.name }), categories },
    )
    .into_response())
}

#[laravel::input]
#[validate(authenticated)]
pub struct Name {
    name: Option<String>,
}

pub async fn store_category(
    member: Member,
    Params(id): Params<u64>,
    Valid(form): Valid<Name>,
) -> laravel::Result<Redirect> {
    let list = checklist(&member, id).await?;
    if let Some(name) = form.name {
        add_category(&list, &limit(&name, 255)).await?;
    }

    Ok(Redirect::back())
}

pub async fn destroy_category(member: Member, Params(ids): Params<(u64, u64)>) -> laravel::Result<Redirect> {
    category(&member, ids).await?.delete().await?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(authenticated)]
pub struct Items {
    text: Option<String>,
}

/// Snel toevoegen: "melk, brood, kaas" geeft drie items.
pub async fn store_items(
    member: Member,
    Params(ids): Params<(u64, u64)>,
    Valid(form): Valid<Items>,
) -> laravel::Result<Redirect> {
    let category = category(&member, ids).await?;
    for title in split_items(form.text.as_deref().unwrap_or_default()) {
        create!(Task {
            household_id: member.household.id,
            list_id: category.list_id,
            list_category_id: Some(category.id),
            title,
            created_by: Some(member.user.id),
        })
        .await?;
    }

    Ok(Redirect::back())
}

/// Checklist: altijd aan en uit te vinken, zonder punten.
pub async fn toggle_item(member: Member, Params(ids): Params<(u64, u64)>) -> laravel::Result<Redirect> {
    let mut item = item(&member, ids).await?;
    let (at, by) = if item.is_completed() {
        (None, None)
    } else {
        (Some(laravel::now().timestamp()), Some(member.user.id))
    };
    update!(item {
        completed_at: at,
        completed_by: by
    })
    .await?;

    Ok(Redirect::back())
}

pub async fn destroy_item(member: Member, Params(ids): Params<(u64, u64)>) -> laravel::Result<Redirect> {
    item(&member, ids).await?.delete().await?;

    Ok(Redirect::back())
}

async fn add_category(list: &TodoList, name: &str) -> laravel::Result<()> {
    let random = usize::try_from(laravel::now().timestamp().as_nanosecond() / 1000 % 6)?;
    create!(ListCategory {
        household_id: list.household_id,
        list_id: list.id,
        name,
        color: CategoryColor::ALL[random],
    })
    .await?;

    Ok(())
}

async fn checklist(member: &Member, id: u64) -> laravel::Result<TodoList> {
    TodoList::first_where(
        TodoList::id.eq(id) & TodoList::household_id.eq(member.household.id) & TodoList::kind.eq(ListType::Checklist),
    )
    .await?
    .or_abort(404)
}

async fn category(member: &Member, (list_id, id): (u64, u64)) -> laravel::Result<ListCategory> {
    let list = checklist(member, list_id).await?;

    ListCategory::first_where(ListCategory::id.eq(id) & ListCategory::list_id.eq(list.id))
        .await?
        .or_abort(404)
}

async fn item(member: &Member, (list_id, id): (u64, u64)) -> laravel::Result<Task> {
    let list = checklist(member, list_id).await?;

    Task::first_where(Task::id.eq(id) & Task::list_id.eq(list.id))
        .await?
        .or_abort(404)
}
