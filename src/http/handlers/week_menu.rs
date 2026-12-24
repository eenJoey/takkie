use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::view::View;
use serde_json::{Value, json};

use super::today::meal_json;
use crate::http::Member;
use crate::models::{HouseholdMember, MealPlanEntry, Recipe};
use crate::support::text::limit;
use crate::support::today;

#[laravel::query]
pub struct Week {
    #[default]
    week: i32,
}

pub async fn show(member: Member, Query(query): Query<Week>) -> laravel::Result<View> {
    let week = query.week.clamp(-520, 520);
    let today = today::date()?;
    let monday = today::monday_of(today)?.checked_add((week * 7).days())?;
    let sunday = monday.checked_add(6.days())?;
    let entries = MealPlanEntry::query()
        .filter(MealPlanEntry::household_id.eq(member.household.id))
        .filter(MealPlanEntry::date.ge(monday) & MealPlanEntry::date.le(sunday))
        .with(MealPlanEntry::recipe)
        .with(MealPlanEntry::cook)
        .get()
        .await?;
    let mut days: Vec<Value> = Vec::new();
    for offset in 0..7 {
        let date = monday.checked_add(offset.days())?;
        days.push(json!({
            "date": date,
            "name": today::day_name(date),
            "label": if date == today { "vandaag".to_owned() } else { today::short_date(date) },
            "is_today": date == today,
            "meal": entries.iter().find(|entry| entry.date == date).map(meal_json),
        }));
    }
    let recipes = recipe_options(member.household.id).await?;
    let mut members = member.household.members().await?;
    members.sort_by_key(|membership| membership.user.name.to_lowercase());
    let members: Vec<Value> = members
        .iter()
        .map(|m| json!({ "id": m.user_id, "name": m.user.name }))
        .collect();
    let title = format!("{} – {}", today::short_date(monday), today::short_date(sunday));

    Ok(view("week-menu", data! { week, title, days, recipes, members }))
}

pub async fn recipe_options(household_id: u64) -> laravel::Result<Vec<Value>> {
    let recipes = Recipe::query()
        .filter(Recipe::household_id.eq(household_id))
        .order_by(Recipe::title)
        .get()
        .await?;

    Ok(recipes
        .iter()
        .map(|recipe| json!({ "id": recipe.id, "title": recipe.title }))
        .collect())
}

#[laravel::input]
#[validate(authenticated)]
pub struct PlanMeal {
    recipe_id: Option<u64>,
    title: Option<String>,
}

pub async fn store(
    member: Member,
    Params(date): Params<Date>,
    Valid(form): Valid<PlanMeal>,
) -> laravel::Result<Redirect> {
    let title = match (form.recipe_id, form.title) {
        (Some(id), _) => {
            let own = Recipe::id.eq(id) & Recipe::household_id.eq(member.household.id);
            Recipe::first_where(own).await?.or_abort(404)?.title
        }
        (None, Some(title)) => limit(&title, 255),
        (None, None) => return Ok(Redirect::back()),
    };
    let (recipe_id, created_by) = (form.recipe_id, Some(member.user.id));
    match entry(&member, date).await? {
        Some(mut entry) => {
            update!(entry {
                recipe_id,
                title,
                created_by
            })
            .await?
        }
        None => {
            create!(MealPlanEntry {
                household_id: member.household.id,
                date,
                recipe_id,
                title,
                created_by
            })
            .await?;
        }
    }

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(authenticated)]
pub struct ChooseCook {
    cook_id: Option<u64>,
}

/// Wie er kookt op een dag met een gerecht; leeg = niemand. Alleen leden van het eigen huishouden.
pub async fn choose_cook(
    member: Member,
    Params(date): Params<Date>,
    Valid(form): Valid<ChooseCook>,
) -> laravel::Result<Redirect> {
    let mut entry = entry(&member, date).await?.or_abort(422)?;
    if let Some(id) = form.cook_id {
        HouseholdMember::of(id, member.household.id).await?.or_abort(422)?;
    }
    update!(entry { cook_id: form.cook_id }).await?;

    Ok(Redirect::back())
}

pub async fn destroy(member: Member, Params(date): Params<Date>) -> laravel::Result<Redirect> {
    if let Some(entry) = entry(&member, date).await? {
        entry.delete().await?;
    }

    Ok(Redirect::back())
}

async fn entry(member: &Member, date: Date) -> laravel::Result<Option<MealPlanEntry>> {
    MealPlanEntry::first_where(MealPlanEntry::household_id.eq(member.household.id) & MealPlanEntry::date.eq(date)).await
}
