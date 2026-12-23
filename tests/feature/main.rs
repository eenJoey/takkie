//! Dezelfde scenario's als de Feature-tests van de PHP-versie, per onderdeel.

mod auth;
mod hero;
mod households;
mod lists;
mod notifications;
mod pages;
mod profile;
mod recipes;
mod rewards;
mod tasks;
mod week_menu;

use app::actions;
use app::models::{Household, HouseholdMember, HouseholdRole, User};
use laravel::model::create;
use laravel::time::ZonedDateTime;
use serde_json::json;

async fn user(name: &str) -> User {
    let email = format!("{}@voorbeeld.nl", name.to_lowercase());
    create!(User {
        name,
        email,
        password: "geheim1",
        email_verified_at: laravel::now()
    })
    .await
    .unwrap()
}

/// Een gebruiker met een eigen huishouden (en dus de vaste takenlijst).
async fn member(name: &str) -> (User, Household) {
    let user = user(name).await;
    let household = actions::create_household(&user, &format!("Huis van {name}"))
        .await
        .unwrap();

    (User::find_or_fail(user.id).await.unwrap(), household)
}

async fn join(household: &Household, name: &str) -> User {
    let user = user(name).await;
    household.add_member(&user, HouseholdRole::Member).await.unwrap();

    user
}

async fn balance(user: &User, household: &Household) -> i64 {
    i64::from(
        HouseholdMember::of(user.id, household.id)
            .await
            .unwrap()
            .unwrap()
            .points_balance,
    )
}

/// "2026-10-27 10:00" in Amsterdam
fn at(time: &str) -> ZonedDateTime {
    format!("{}[Europe/Amsterdam]", time.replace(' ', "T")).parse().unwrap()
}

fn toast(kind: &str, message: &str) -> serde_json::Value {
    json!({ "type": kind, "message": message })
}
