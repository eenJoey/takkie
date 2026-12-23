use app::actions;
use app::models::*;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::json;

use crate::{member, toast};

async fn recipe(household: &Household, title: &str, public: bool, items: &[&str], tags: &[&str]) -> Recipe {
    let recipe = create!(Recipe {
        household_id: household.id,
        title,
        slug: Recipe::unique_slug(title).await.unwrap(),
        visibility: if public {
            RecipeVisibility::Public
        } else {
            RecipeVisibility::Private
        },
        published_at: public.then(|| laravel::now().timestamp()),
    })
    .await
    .unwrap();
    for text in items {
        create!(RecipeIngredient {
            household_id: household.id,
            recipe_id: recipe.id,
            text: *text
        })
        .await
        .unwrap();
    }
    for name in tags {
        create!(RecipeTag {
            household_id: household.id,
            recipe_id: recipe.id,
            name: *name,
            slug: app::models::recipe::slugify(name),
        })
        .await
        .unwrap();
    }

    recipe
}

async fn items(recipe: &Recipe) -> Vec<(String, bool)> {
    let items = recipe.ordered_ingredients().await.unwrap();
    items.into_iter().map(|item| (item.text, item.is_checked)).collect()
}

fn pairs(items: &[(&str, bool)]) -> Vec<(String, bool)> {
    items
        .iter()
        .map(|(text, checked)| ((*text).to_owned(), *checked))
        .collect()
}

async fn fresh(recipe: &Recipe) -> Recipe {
    Recipe::find_or_fail(recipe.id).await.unwrap()
}

#[laravel::test]
async fn a_recipe_is_saved_with_items_and_unique_tags(app: Application) -> laravel::Result<()> {
    let (joey, household) = member("Joey").await;
    app.post("/recipes")
        .form([
            ("title", "Pasta pesto"),
            ("items[]", "Pasta"),
            ("items[]", "Pesto"),
            ("instructions", "Kook de pasta.\nRoer de pesto erdoor."),
            ("tags", "Vegetarisch, snel, vegetarisch"),
            ("servings", ""),
        ])
        .acting_as(&joey)
        .await
        .assert_redirect_to("/recipes/pasta-pesto");
    let saved = Recipe::query().first().await?.unwrap();
    assert!(!saved.is_public() && saved.servings.is_none());
    assert_eq!(items(&saved).await, pairs(&[("Pasta", false), ("Pesto", false)]));
    let mut tags: Vec<String> = saved.ordered_tags().await?.into_iter().map(|tag| tag.slug).collect();
    tags.sort();
    assert_eq!(tags, ["snel", "vegetarisch"]);

    for (title, slug) in [("Soep", "soep"), ("Soep", "soep-2"), ("Discover", "discover-recept")] {
        assert_eq!(recipe(&household, title, false, &[], &[]).await.slug, slug);
    }
    app.post("/recipes")
        .from("/recipes/create")
        .form([("title", "Te veel"), ("servings", "99"), ("items[]", "Bewaar mij")])
        .acting_as(&joey)
        .follow_redirects()
        .await
        .assert_see("Aantal personen mag maximaal 50 zijn.")
        .assert_see("Bewaar mij");

    Ok(())
}

#[laravel::test]
async fn the_book_shows_own_recipes_with_counts_and_search(app: Application) -> laravel::Result<()> {
    let (joey, household) = member("Joey").await;
    let (_, foreign) = member("Buur").await;
    let pasta = recipe(&household, "Pasta pesto", false, &["Pasta", "Pesto", "Kaas"], &[]).await;
    recipe(&household, "Tomatensoep", false, &["Tomaten"], &[]).await;
    recipe(&foreign, "Andermans taart", false, &[], &[]).await;
    let first = &pasta.ordered_ingredients().await?[0];
    let base = format!("/recipes/{}", pasta.slug);
    app.post(format!("{base}/items/{}/toggle", first.id))
        .acting_as(&joey)
        .await
        .assert_redirect();
    app.get("/recipes")
        .acting_as(&joey)
        .await
        .assert_see("3 items")
        .assert_see("2 open")
        .assert_see("Tomatensoep")
        .assert_dont_see("Andermans taart");
    app.get("/recipes?q=kaas")
        .acting_as(&joey)
        .await
        .assert_see("Pasta pesto")
        .assert_dont_see("Tomatensoep");
    app.post(format!("{base}/reset"))
        .acting_as(&joey)
        .await
        .assert_redirect();
    assert!(items(&pasta).await.iter().all(|(_, checked)| !checked));

    Ok(())
}

#[laravel::test]
async fn editing_keeps_checked_items_and_can_publish(app: Application) -> laravel::Result<()> {
    let (joey, household) = member("Joey").await;
    let pasta = recipe(&household, "Pasta pesto", false, &["Pasta", "Pesto"], &[]).await;
    let mut first = pasta.ordered_ingredients().await?.remove(0);
    update!(first { is_checked: true }).await?;
    app.get("/recipes/pasta-pesto/edit")
        .acting_as(&joey)
        .await
        .assert_ok()
        .assert_see("Recept bewerken");
    app.put("/recipes/pasta-pesto")
        .form([
            ("title", "Pasta pesto"),
            ("items[]", "Pasta"),
            ("items[]", "Parmezaan"),
            ("is_public", "1"),
        ])
        .acting_as(&joey)
        .await
        .assert_redirect_to("/recipes/pasta-pesto");
    assert_eq!(items(&pasta).await, pairs(&[("Pasta", true), ("Parmezaan", false)]));
    let saved = fresh(&pasta).await;
    assert!(saved.is_public() && saved.published_at.is_some());

    Ok(())
}

#[laravel::test]
async fn private_recipes_do_not_exist_for_others_and_public_ones_are_read_only(
    app: Application,
) -> laravel::Result<()> {
    let (joey, _) = member("Joey").await;
    let (_, foreign) = member("Buur").await;
    let secret = recipe(&foreign, "Geheim recept", false, &["Zout"], &[]).await;
    let public = recipe(&foreign, "Openbare lasagne", true, &["Lasagnebladen"], &["Italiaans"]).await;
    for path in [
        "/recipes/geheim-recept",
        "/recipes/geheim-recept/edit",
        "/recipes/openbare-lasagne/edit",
    ] {
        app.get(path).acting_as(&joey).await.assert_not_found();
    }
    app.get("/recipes/geheim-recept").await.assert_not_found();
    app.get("/recipes/openbare-lasagne")
        .await
        .assert_ok()
        .assert_see("Lasagnebladen")
        .assert_see("#Italiaans")
        .assert_see("Inloggen")
        .assert_dont_see("Bewerken")
        .assert_dont_see("Reset lijst");

    let toggle = |recipe: &Recipe, item: u64| format!("/recipes/{}/items/{item}/toggle", recipe.slug);
    let public_item = public.ordered_ingredients().await?[0].id;
    app.post(toggle(&public, public_item))
        .acting_as(&joey)
        .await
        .assert_forbidden();
    app.post("/recipes/openbare-lasagne/reset")
        .acting_as(&joey)
        .await
        .assert_forbidden();
    app.delete("/recipes/openbare-lasagne")
        .acting_as(&joey)
        .await
        .assert_forbidden();
    app.put("/recipes/openbare-lasagne")
        .form([("title", "Gekaapt")])
        .acting_as(&joey)
        .await
        .assert_not_found();
    let secret_item = secret.ordered_ingredients().await?[0].id;
    app.post(toggle(&secret, secret_item))
        .acting_as(&joey)
        .await
        .assert_not_found();
    app.post("/recipes/geheim-recept/copy")
        .acting_as(&joey)
        .await
        .assert_not_found();
    assert_eq!(items(&public).await, pairs(&[("Lasagnebladen", false)]));
    assert_eq!(fresh(&public).await.title, "Openbare lasagne");

    Ok(())
}

#[laravel::test]
async fn discover_searches_title_ingredient_and_tag(app: Application) -> laravel::Result<()> {
    let (_, household) = member("Joey").await;
    recipe(&household, "Groene curry", true, &["Kokosmelk"], &["Thais"]).await;
    recipe(&household, "Pannenkoeken", true, &["Bloem", "Melk"], &[]).await;
    recipe(&household, "Geheime saus", false, &["Kokosmelk"], &[]).await;
    for (query, seen, hidden) in [
        ("", "Pannenkoeken", "Geheime saus"),
        ("?q=kokos", "Groene curry", "Pannenkoeken"),
        ("?q=pannenkoek", "Pannenkoeken", "Groene curry"),
        ("?q=thais", "Groene curry", "Pannenkoeken"),
        ("?tag=thais", "Groene curry", "Pannenkoeken"),
        ("?q=100%25", "Geen openbare recepten gevonden.", "Groene curry"),
    ] {
        app.get(format!("/recipes/discover{query}"))
            .await
            .assert_ok()
            .assert_see(seen)
            .assert_dont_see(hidden);
    }
    for number in 0..20 {
        recipe(&household, &format!("Soep {number}"), true, &[], &[]).await;
    }
    app.get("/recipes/discover")
        .await
        .assert_see_html("page=2")
        .assert_dont_see("Groene curry");
    app.get("/recipes/discover?page=2").await.assert_see("Groene curry");

    Ok(())
}

#[laravel::test]
async fn a_public_recipe_can_be_copied_once_and_deleted(app: Application) -> laravel::Result<()> {
    let (joey, household) = member("Joey").await;
    let (_, foreign) = member("Buur").await;
    let source = recipe(&foreign, "Lasagne", true, &["Pasta", "Saus"], &["Italiaans"]).await;
    app.get("/recipes/lasagne")
        .acting_as(&joey)
        .await
        .assert_see("Toevoegen aan mijn recepten");
    for _ in 0..2 {
        app.post("/recipes/lasagne/copy")
            .acting_as(&joey)
            .await
            .assert_redirect_to("/recipes/lasagne-2");
    }
    app.get("/recipes/lasagne")
        .acting_as(&joey)
        .await
        .assert_see("Staat al in je recepten");
    let copies = Recipe::query()
        .filter(Recipe::household_id.eq(household.id))
        .get()
        .await?;
    assert_eq!(copies.len(), 1);
    let copy = &copies[0];
    assert!(copy.is_copy() && !copy.is_public());
    assert_eq!(items(copy).await, pairs(&[("Pasta", false), ("Saus", false)]));

    // alleen-lezen, afvinken kan wel
    app.get("/recipes/lasagne-2/edit")
        .acting_as(&joey)
        .await
        .assert_forbidden();
    let item = copy.ordered_ingredients().await?[0].id;
    app.post(format!("/recipes/lasagne-2/items/{item}/toggle"))
        .acting_as(&joey)
        .await
        .assert_redirect();
    assert!(items(copy).await[0].1);

    source.delete().await?;
    app.get("/recipes/lasagne-2")
        .acting_as(&joey)
        .await
        .assert_see("Het originele recept is verwijderd")
        .assert_dont_see("Bewerken");
    app.get("/recipes/lasagne-2/edit")
        .acting_as(&joey)
        .await
        .assert_forbidden();
    app.delete("/recipes/lasagne-2")
        .acting_as(&joey)
        .await
        .assert_redirect_to("/recipes");
    assert_eq!(Recipe::query().count().await?, 0);

    // een eigen recept is geen kopie en kan niet weg
    recipe(&household, "Eigen", true, &[], &[]).await;
    app.delete("/recipes/eigen").acting_as(&joey).await.assert_forbidden();
    app.post("/recipes/eigen/copy")
        .acting_as(&joey)
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn copies_follow_changes_of_the_original(app: Application) -> laravel::Result<()> {
    app.freeze_second();
    let (joey, household) = member("Joey").await;
    let (buur, foreign) = member("Buur").await;
    let source = recipe(&foreign, "Lasagne", true, &["Pasta", "Saus"], &[]).await;
    let copy = actions::copy_public_recipe(&joey, &source, household.id).await?;
    let mut pasta = copy.ordered_ingredients().await?.remove(0);
    update!(pasta { is_checked: true }).await?;
    let save = |title: &'static str, extra: &'static str| {
        let form = [
            ("title", title),
            ("items[]", "Pasta"),
            ("items[]", "Saus"),
            ("items[]", extra),
            ("is_public", "1"),
        ];
        app.put("/recipes/lasagne").form(form).acting_as(&buur)
    };
    let copy_url = format!("/recipes/{}", copy.slug);

    // opslaan zonder wijziging: geen melding
    save("Lasagne", "").await.assert_redirect();
    assert!(fresh(&source).await.content_changed_at.is_none());

    app.travel(1.minute());
    save("Lasagne de luxe", "Kaas").await.assert_redirect();
    app.get("/recipes").acting_as(&joey).await.assert_see("Nieuwe versie");
    app.get(&copy_url)
        .acting_as(&joey)
        .await
        .assert_see("Het originele recept is aangepast.");
    app.post(format!("{copy_url}/update/accept"))
        .acting_as(&joey)
        .await
        .assert_session_has("flash.toast", toast("success", "Nieuwe versie overgenomen"));
    assert_eq!(fresh(&copy).await.title, "Lasagne de luxe");
    assert_eq!(
        items(&copy).await,
        pairs(&[("Pasta", true), ("Saus", false), ("Kaas", false)])
    );
    app.get("/recipes")
        .acting_as(&joey)
        .await
        .assert_dont_see("Nieuwe versie");

    // negeren geldt tot de volgende wijziging
    app.travel(1.minute());
    save("Lasagne 3", "Kaas").await.assert_redirect();
    app.post(format!("{copy_url}/update/dismiss"))
        .acting_as(&joey)
        .await
        .assert_redirect();
    assert_eq!(fresh(&copy).await.title, "Lasagne de luxe");
    app.get("/recipes")
        .acting_as(&joey)
        .await
        .assert_dont_see("Nieuwe versie");
    app.travel(1.minute());
    save("Lasagne 4", "Kaas").await.assert_redirect();
    app.get("/recipes").acting_as(&joey).await.assert_see("Nieuwe versie");

    Ok(())
}

#[laravel::test]
async fn portions_are_recalculated_without_saving(app: Application) -> laravel::Result<()> {
    let (joey, _) = member("Joey").await;
    app.post("/recipes")
        .form([
            ("title", "Burrito"),
            ("servings", "4"),
            ("items[]", "300 g gehakt"),
            ("items[]", "naar smaak kaas"),
            ("is_public", "1"),
        ])
        .acting_as(&joey)
        .await
        .assert_redirect();
    app.get("/recipes/burrito")
        .await
        .assert_see("4 personen")
        .assert_see("300 g gehakt");
    app.get("/recipes/burrito?personen=2")
        .await
        .assert_see("2 personen")
        .assert_see("150 g gehakt")
        .assert_see("naar smaak kaas")
        .assert_see("Omgerekend van 4 naar 2 personen");
    for weird in ["0", "9999", "abc"] {
        app.get(format!("/recipes/burrito?personen={weird}")).await.assert_ok();
    }
    assert_eq!(
        items(&Recipe::query().first().await?.unwrap()).await[0].0,
        "300 g gehakt"
    );

    Ok(())
}

#[laravel::test]
async fn naar_takkie_returns_the_recipe_for_the_form(app: Application) -> laravel::Result<()> {
    let (joey, _) = member("Joey").await;
    let send = |body: serde_json::Value| app.post("/recipes/import-schema").json(&body).acting_as(&joey);
    send(json!({
        "recipe": {
            "name": "Broodje pittige kip",
            "recipeYield": "4",
            "recipeIngredient": ["60 g peen julienne", "60 g taugé"],
            "recipeInstructions": [{ "@type": "HowToStep", "text": "Doe de peen in een kom." }],
            "keywords": ["Lunch"],
        },
        "url": "https://www.ah.nl/x",
    }))
    .await
    .assert_ok()
    .assert_json(json!({
        "title": "Broodje pittige kip",
        "servings": 4,
        "items": ["60 g peen julienne", "60 g taugé"],
        "tags": "Lunch",
        "instructions": "Doe de peen in een kom.\n\nBron: https://www.ah.nl/x",
    }));
    // rommel: geen bron-link met javascript, en zonder naam een nette weigering
    send(json!({ "recipe": { "name": "Soep", "recipeIngredient": [{ "x": 1 }, "ui"] }, "url": "javascript:alert(1)" }))
        .await
        .assert_ok()
        .assert_json(json!({ "items": ["ui"], "instructions": "" }));
    send(json!({ "recipe": {} }))
        .await
        .assert_unprocessable()
        .assert_see("Geen recept gevonden op deze pagina");
    app.post("/recipes/import")
        .json(json!({ "url": "http://127.0.0.1/" }))
        .acting_as(&joey)
        .await
        .assert_unprocessable()
        .assert_see("Dit adres is niet toegestaan");

    Ok(())
}
