use laravel::db;

use super::award_xp;
use super::hero::XpFor;
use crate::models::{HeroClass, HouseholdMember, MealPlanEntry, Recipe, User, XpEvent, XpSource};
use crate::support::hero::XpGain;
use crate::support::{refused, text, today};

const BASE_XP: u32 = 10;
const WEEKMENU_XP: u32 = 15;
const NEW_RECIPE_XP: u32 = 20;

fn cooked(user_id: u64, household_id: u64) -> db::Condition {
    XpEvent::household_id.eq(household_id) & XpEvent::user_id.eq(user_id) & XpEvent::source.eq(XpSource::Cooked)
}

pub async fn cooked_today(user_id: u64, household_id: u64) -> laravel::Result<bool> {
    XpEvent::query()
        .filter(cooked(user_id, household_id) & XpEvent::date.eq(today::date()?))
        .exists()
        .await
}

pub async fn cook_meal(user: &User, household_id: u64, recipe: Option<&Recipe>) -> laravel::Result<XpGain> {
    if recipe.is_some_and(|recipe| recipe.household_id != household_id) {
        return Err(refused("Dit recept hoort niet bij dit huishouden"));
    }

    db::transaction(async |_| {
        if HouseholdMember::lock(user.id, household_id).await?.is_none() {
            return Err(refused("Je hoort niet bij dit huishouden"));
        }
        if cooked_today(user.id, household_id).await? {
            return Err(refused("Je hebt vandaag al gekookt. Morgen weer!"));
        }

        let xp = match recipe {
            None => BASE_XP,
            Some(recipe) => {
                let cooked_before = XpEvent::query()
                    .filter(cooked(user.id, household_id) & XpEvent::recipe_id.eq(recipe.id))
                    .exists()
                    .await?;
                let on_menu = MealPlanEntry::query()
                    .filter(MealPlanEntry::household_id.eq(household_id) & MealPlanEntry::recipe_id.eq(recipe.id))
                    .filter(MealPlanEntry::date.eq(today::date()?))
                    .exists()
                    .await?;
                match (cooked_before, on_menu) {
                    (false, _) => NEW_RECIPE_XP,
                    (true, true) => WEEKMENU_XP,
                    (true, false) => BASE_XP,
                }
            }
        };

        award_xp(
            user.id,
            household_id,
            HeroClass::Chef,
            xp,
            XpFor {
                source: XpSource::Cooked,
                label: recipe.map_or_else(|| "Gekookt".to_owned(), |recipe| text::limit(&recipe.title, 255)),
                task_completion_id: None,
                recipe_id: recipe.map(|recipe| recipe.id),
            },
        )
        .await
    })
    .await
}
