use laravel::prelude::*;
use laravel::view::View;
use serde_json::{Value, json};

use super::week_menu::recipe_options;
use crate::actions;
use crate::http::Member;
use crate::models::{HeroClass, MealPlanEntry, Recipe, XpEvent};
use crate::support::flash::{Celebration, Flash, refusal};
use crate::support::hero::{ClassProgress, Hero, MAX_PRESTIGE, rank};
use crate::support::today;

pub async fn show(member: Member) -> laravel::Result<View> {
    let Member { user, household } = member;
    let hero = Hero::of(user.id, household.id).await?;
    let menu = MealPlanEntry::query()
        .filter(MealPlanEntry::household_id.eq(household.id) & MealPlanEntry::date.eq(today::date()?))
        .with(MealPlanEntry::recipe)
        .with(MealPlanEntry::cook)
        .first()
        .await?
        .map(|entry| super::today::meal_json(&entry));

    let mut members = household.members().await?;
    members.sort_by_key(|membership| membership.user.name.to_lowercase());
    let mut guild = Vec::new();
    for membership in &members {
        let hero = Hero::of(membership.user_id, household.id).await?;
        guild.push((hero.level(), membership.user.card(), hero.best()));
    }
    guild.sort_by_key(|(level, _, _)| std::cmp::Reverse(*level));
    let guild: Vec<Value> = guild
        .into_iter()
        .map(|(level, user, best)| json!({ "level": level, "user": user, "best": best.map(|b| b.card()) }))
        .collect();

    let recent = XpEvent::query()
        .filter(XpEvent::household_id.eq(household.id) & XpEvent::user_id.eq(user.id))
        .order_by(XpEvent::id.desc())
        .limit(8)
        .get()
        .await?;
    let recent: Vec<Value> = recent
        .iter()
        .map(|event| {
            json!({
                "emoji": event.hero_class.emoji(),
                "label": event.label.as_deref().unwrap_or(event.hero_class.label()),
                "amount": event.amount,
            })
        })
        .collect();

    Ok(view(
        "hero",
        data! {
            level => hero.level(),
            best => hero.best().map(|best| best.card()),
            classes => hero.classes.iter().map(ClassProgress::card).collect::<Vec<_>>(),
            cooked_today => actions::cooked_today(user.id, household.id).await?,
            recipes => recipe_options(household.id).await?,
            guild_level => Hero::guild_level(household.id).await?,
            menu,
            guild,
            recent,
        },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Cook {
    recipe_id: Option<u64>,
}

pub async fn cook(member: Member, Valid(form): Valid<Cook>) -> laravel::Result<Redirect> {
    let recipe = match form.recipe_id {
        Some(id) => Recipe::first_where(Recipe::id.eq(id) & Recipe::household_id.eq(member.household.id)).await?,
        None => None,
    };

    match actions::cook_meal(&member.user, member.household.id, recipe.as_ref()).await {
        Ok(gain) => Ok(Flash::success(format!("🍳 Lekker gekookt! {}", gain.toast()))
            .confetti()
            .celebrate_level(Some(&gain))
            .back()),
        Err(error) => refusal(error),
    }
}

pub async fn prestige(member: Member, Params(class): Params<HeroClass>) -> laravel::Result<Redirect> {
    let progress = match actions::prestige(&member.user, member.household.id, class).await {
        Ok(progress) => progress,
        Err(error) => return refusal(error),
    };
    let bonus = progress.bonus_percent();
    let rank = rank(progress.prestige);

    Ok(Flash::default()
        .celebrate(rank.map(|rank| Celebration {
            emoji: rank.emoji.to_owned(),
            heading: format!("{} {}!", rank.label, class.label()),
            text: if progress.prestige >= MAX_PRESTIGE {
                format!("Legende! Je levelt nu eindeloos door, met +{bonus}% XP.")
            } else {
                format!("Terug naar level 1, met voortaan +{bonus}% XP in deze klasse.")
            },
            big: true,
        }))
        .back())
}
