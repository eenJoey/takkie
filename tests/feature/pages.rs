use app::models::*;
use laravel::model::create;
use laravel::testing::prelude::*;

use crate::{join, member, user};

#[laravel::test]
async fn every_page_renders_for_a_member(app: Application) -> laravel::Result<()> {
    let (joey, _) = member("Joey").await;
    for (path, text) in [
        ("/dashboard", "Wat staat er op de planning?"),
        ("/lijstjes", "Nog geen lijstjes."),
        ("/taken", "Nog geen taken"),
        ("/rewards", "Scorebord"),
        ("/recipes", "Nog geen recepten gevonden."),
        ("/recipes/create", "Recept uit een link"),
        ("/recipes/naar-takkie", "Opdracht-code kopiëren"),
        ("/recipes/discover", "Geen openbare recepten gevonden."),
        ("/weekmenu", "maandag"),
        ("/household", "Nog geen openstaande uitnodigingen."),
        ("/profiel", "Starttabblad"),
        ("/held", "Ik heb gekookt"),
    ] {
        app.get(path)
            .acting_as(&joey)
            .await
            .assert_ok()
            .assert_see(text)
            .assert_see("Uitloggen")
            .assert_see_html(r#"id="takkie-splash""#)
            .assert_see_html(r#"rel="manifest""#);
    }

    Ok(())
}

#[laravel::test]
async fn guests_go_to_login_and_newcomers_to_onboarding(app: Application) -> laravel::Result<()> {
    for path in [
        "/",
        "/lijstjes",
        "/recipes",
        "/recipes/create",
        "/profiel",
        "/onboarding",
    ] {
        app.get(path).await.assert_redirect_to("/login");
    }
    let sam = user("Sam").await;
    for path in ["/", "/lijstjes", "/taken"] {
        app.get(path).acting_as(&sam).await.assert_redirect_to("/onboarding");
    }
    app.get("/onboarding")
        .acting_as(&sam)
        .await
        .assert_ok()
        .assert_see("Welkom bij Takkie!");
    app.get("/recipes/discover").await.assert_ok().assert_see("Inloggen");
    app.get("/bestaat-niet")
        .await
        .assert_not_found()
        .assert_see("Pagina niet gevonden");

    Ok(())
}

/// Wat gebruikers typen mag nooit als HTML of script op de pagina komen.
#[laravel::test]
async fn user_text_is_escaped_everywhere(app: Application) -> laravel::Result<()> {
    let (mut joey, household) = member("Joey").await;
    let evil = r#"<script>alert(1)</script>"'`${1}"#;
    laravel::model::update!(joey { name: evil }).await?;
    join(&household, "Sam").await;
    let list = household.tasks_list().await?;
    create!(Task {
        household_id: household.id,
        list_id: list.id,
        title: evil,
        description: Some(evil.to_owned()),
        due_date: Some(app::support::today::date()?),
    })
    .await?;
    create!(Reward {
        household_id: household.id,
        title: evil,
        cost_points: 5u32
    })
    .await?;
    app.post("/recipes")
        .form([
            ("title", evil),
            ("instructions", evil),
            ("items[]", evil),
            ("tags", evil),
            ("is_public", "1"),
        ])
        .acting_as(&joey)
        .await
        .assert_redirect();
    let slug = Recipe::query().first().await?.unwrap().slug;

    for path in [
        "/dashboard",
        "/taken",
        "/rewards",
        "/recipes",
        "/held",
        "/household",
        "/profiel",
        "/weekmenu",
    ] {
        app.get(path)
            .acting_as(&joey)
            .await
            .assert_ok()
            .assert_dont_see_html("<script>alert");
    }
    for path in [
        format!("/recipes/{slug}"),
        format!("/recipes/{slug}/edit"),
        "/recipes/discover".to_owned(),
    ] {
        app.get(&path)
            .acting_as(&joey)
            .await
            .assert_ok()
            .assert_dont_see_html("<script>alert");
    }

    Ok(())
}
