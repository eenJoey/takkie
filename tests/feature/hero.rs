use app::actions;
use app::models::*;
use app::support::hero::Hero;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::civil::Date;

use crate::{at, member, toast};

async fn earned(user: &User, household: &Household, class: HeroClass) -> u32 {
    let hero = Hero::of(user.id, household.id).await.unwrap();
    hero.classes
        .iter()
        .find(|progress| progress.class == class)
        .unwrap()
        .earned
}

async fn cleaning(household: &Household, class: Option<HeroClass>, points: u32) -> Task {
    let list = household.tasks_list().await.unwrap();
    create!(Task {
        household_id: household.id,
        list_id: list.id,
        title: "Stofzuigen",
        points,
        hero_class: class,
        recurrence_type: RecurrenceType::Daily,
        due_date: Some("2026-10-30".parse::<Date>().unwrap()),
    })
    .await
    .unwrap()
}

#[laravel::test]
async fn completing_a_task_gives_xp_in_its_class(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2026-10-30 18:00"));
    let (joey, household) = member("Joey").await;
    let task = cleaning(&household, Some(HeroClass::Cleaner), 10).await;
    let url = format!("/taken/{}/complete", task.id);
    app.post(&url)
        .acting_as(&joey)
        .await
        .assert_session_has("flash.toast", toast("success", "🎉 +10 punten! · +10 🧹 XP"))
        .assert_session_has("flash.celebration", serde_json::Value::Null);
    app.post(&url)
        .acting_as(&joey)
        .await
        .assert_session_has("flash.celebration.heading", "Schoonmaker level 2!");
    // minstens 10 XP, en zonder klasse niets
    actions::complete_task(&joey, cleaning(&household, Some(HeroClass::Cleaner), 3).await.id).await?;
    assert!(
        actions::complete_task(&joey, cleaning(&household, None, 40).await.id)
            .await?
            .xp
            .is_none()
    );
    assert_eq!(earned(&joey, &household, HeroClass::Cleaner).await, 30);
    assert_eq!(earned(&joey, &household, HeroClass::Chef).await, 0);

    // XP blijft binnen het huishouden
    let work = actions::create_household(&joey, "Werk").await?;
    assert_eq!(earned(&joey, &work, HeroClass::Cleaner).await, 0);

    Ok(())
}

#[laravel::test]
async fn cooking_gives_chef_xp_once_a_day(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2026-10-30 18:00"));
    let (joey, household) = member("Joey").await;
    let recipe = create!(Recipe {
        household_id: household.id,
        title: "Lasagne",
        slug: "lasagne"
    })
    .await?;
    let cook = || {
        app.post("/held/koken")
            .form([("recipe_id", recipe.id)])
            .acting_as(&joey)
    };
    cook().await.assert_session_has("flash.toast.type", "success");
    cook().await.assert_session_has("flash.toast.type", "error");
    app.get("/held").acting_as(&joey).await.assert_see("Vandaag al gekookt");
    assert_eq!(earned(&joey, &household, HeroClass::Chef).await, 20); // eerste keer dit recept

    app.travel_to(at("2026-10-31 18:00"));
    create!(MealPlanEntry {
        household_id: household.id,
        date: "2026-10-31".parse::<Date>()?,
        recipe_id: Some(recipe.id),
        title: "Lasagne",
    })
    .await?;
    cook().await.assert_redirect();
    assert_eq!(earned(&joey, &household, HeroClass::Chef).await, 35); // weekmenu
    app.travel_to(at("2026-11-01 18:00"));
    cook().await.assert_redirect();
    assert_eq!(earned(&joey, &household, HeroClass::Chef).await, 45);

    Ok(())
}

#[laravel::test]
async fn prestige_needs_level_50_and_adds_ten_percent(app: Application) -> laravel::Result<()> {
    let (joey, household) = member("Joey").await;
    let prestige = || app.post("/held/prestige/chef").acting_as(&joey);
    prestige().await.assert_session_has("flash.toast.type", "error");
    assert_eq!(HeroPrestige::query().count().await?, 0);

    // ruim genoeg XP voor level 50
    create!(XpEvent {
        household_id: household.id,
        user_id: joey.id,
        hero_class: HeroClass::Chef,
        amount: 1_000_000u32,
        source: XpSource::Task,
        date: app::support::today::date()?,
        created_at: laravel::now(),
    })
    .await?;
    app.get("/held")
        .acting_as(&joey)
        .await
        .assert_see("Maximaal level bereikt!")
        .assert_see("⭐ Prestige");
    prestige()
        .await
        .assert_session_has("flash.celebration.heading", "Brons Chef!");
    app.post("/held/koken").acting_as(&joey).await.assert_redirect();
    assert_eq!(earned(&joey, &household, HeroClass::Chef).await, 1_000_011);

    Ok(())
}
