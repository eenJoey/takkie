use app::models::*;
use laravel::model::create;
use laravel::testing::prelude::*;

use crate::{at, member};

async fn recipe(household: &Household, title: &str) -> Recipe {
    let slug = Recipe::unique_slug(title).await.unwrap();
    create!(Recipe {
        household_id: household.id,
        title,
        slug
    })
    .await
    .unwrap()
}

#[laravel::test]
async fn a_week_can_be_browsed_planned_and_cleared(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2026-10-27 10:00"));
    let (joey, household) = member("Joey").await;
    let lasagne = recipe(&household, "Lasagne").await;
    app.get("/weekmenu")
        .acting_as(&joey)
        .await
        .assert_see_in_order(&["26 okt. – 1 nov.", "maandag", "vandaag", "zondag"])
        .assert_see("Lasagne");
    app.get("/weekmenu?week=1")
        .acting_as(&joey)
        .await
        .assert_see("2 nov. – 8 nov.")
        .assert_see("Naar deze week");

    let id = lasagne.id.to_string();
    let plan = |date: &str, field: &'static str, value: &str| {
        app.post(format!("/weekmenu/{date}"))
            .form([(field, value.to_owned())])
            .acting_as(&joey)
    };
    plan("2026-10-27", "recipe_id", &id).await.assert_redirect();
    plan("2026-10-28", "title", "  Friet halen ").await.assert_redirect();
    let planned = MealPlanEntry::query().order_by(MealPlanEntry::date).get().await?;
    assert_eq!(
        (planned[0].recipe_id, planned[0].title.as_str()),
        (Some(lasagne.id), "Lasagne")
    );
    assert_eq!((planned[1].recipe_id, planned[1].title.as_str()), (None, "Friet halen"));
    // dezelfde dag opnieuw kiezen vervangt
    plan("2026-10-27", "title", "Pizza").await.assert_redirect();
    assert_eq!(MealPlanEntry::query().count().await?, 2);
    app.get("/dashboard").acting_as(&joey).await.assert_see("Pizza");
    app.delete("/weekmenu/2026-10-27")
        .acting_as(&joey)
        .await
        .assert_redirect();
    assert_eq!(MealPlanEntry::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn only_own_recipes_and_real_dates(app: Application) -> laravel::Result<()> {
    let (joey, _) = member("Joey").await;
    let (_, foreign) = member("Buur").await;
    let secret = recipe(&foreign, "Geheim").await;
    app.get("/weekmenu").acting_as(&joey).await.assert_dont_see("Geheim");
    app.post("/weekmenu/2026-10-27")
        .form([("recipe_id", secret.id)])
        .acting_as(&joey)
        .await
        .assert_not_found();
    app.post("/weekmenu/2026-02-30")
        .form([("title", "x")])
        .acting_as(&joey)
        .await
        .assert_not_found();
    assert_eq!(MealPlanEntry::query().count().await?, 0);

    Ok(())
}
