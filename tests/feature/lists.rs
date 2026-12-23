use app::models::*;
use app::support::hero;
use laravel::model::{create, update};
use laravel::testing::prelude::*;

use crate::{join, member};

async fn checklist(app: &Application, user: &User, name: &str) -> (TodoList, ListCategory) {
    app.post("/lijstjes")
        .form([("name", name)])
        .acting_as(user)
        .await
        .assert_redirect();
    let list = TodoList::first_where(TodoList::name.eq(name)).await.unwrap().unwrap();
    let category = ListCategory::first_where(ListCategory::list_id.eq(list.id))
        .await
        .unwrap()
        .unwrap();

    (list, category)
}

#[laravel::test]
async fn lists_are_created_searched_and_deleted(app: Application) -> laravel::Result<()> {
    let (joey, household) = member("Joey").await;
    let (buur, _) = member("Buur").await;
    let (list, category) = checklist(&app, &joey, "Vakantie").await;
    assert_eq!(category.name, "Vakantie");
    checklist(&app, &joey, "Boodschappen").await;
    let (foreign, _) = checklist(&app, &buur, "Andermans lijst").await;

    app.get("/lijstjes")
        .acting_as(&joey)
        .await
        .assert_see("Vakantie")
        .assert_see("1 categorie")
        .assert_dont_see("Andermans lijst")
        .assert_dont_see("Huishoudtaken");
    app.get("/lijstjes?q=vaka")
        .acting_as(&joey)
        .await
        .assert_see("Vakantie")
        .assert_dont_see("Boodschappen");

    // niet van een ander, en nooit de vaste takenlijst
    let tasks = household.tasks_list().await?;
    for id in [foreign.id, tasks.id] {
        app.delete(format!("/lists/{id}"))
            .acting_as(&joey)
            .await
            .assert_not_found();
        assert!(TodoList::find(id).await?.is_some());
    }
    app.get(format!("/lists/{}", foreign.id))
        .acting_as(&joey)
        .await
        .assert_not_found();
    app.get(format!("/lists/{}", tasks.id))
        .acting_as(&joey)
        .await
        .assert_redirect_to("/taken");
    app.delete(format!("/lists/{}", list.id))
        .acting_as(&joey)
        .await
        .assert_redirect();
    assert!(TodoList::find(list.id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn items_are_added_checked_and_deleted(app: Application) -> laravel::Result<()> {
    let (joey, household) = member("Joey").await;
    let (list, category) = checklist(&app, &joey, "Boodschappen").await;
    let base = format!("/lists/{}", list.id);
    app.post(format!("{base}/categories"))
        .form([("name", "Drogist")])
        .acting_as(&joey)
        .await
        .assert_redirect();
    app.post(format!("{base}/categories/{}/items", category.id))
        .form([("text", "melk, brood;kaas")])
        .acting_as(&joey)
        .await
        .assert_redirect();
    let items = Task::query()
        .filter(Task::list_id.eq(list.id))
        .order_by(Task::id)
        .get()
        .await?;
    let titles: Vec<&str> = items.iter().map(|item| item.title.as_str()).collect();
    assert_eq!(titles, ["melk", "brood", "kaas"]);
    assert_eq!((items[0].household_id, items[0].points), (household.id, 0));
    app.get(&base)
        .acting_as(&joey)
        .await
        .assert_see("Drogist")
        .assert_see("3 open")
        .assert_see("kaas");

    let toggle = format!("{base}/items/{}/toggle", items[0].id);
    app.post(&toggle).acting_as(&joey).await.assert_redirect();
    assert_eq!(Task::find_or_fail(items[0].id).await?.completed_by, Some(joey.id));
    app.post(&toggle).acting_as(&joey).await.assert_redirect();
    let item = Task::find_or_fail(items[0].id).await?;
    assert!(item.completed_at.is_none() && item.completed_by.is_none());

    app.delete(format!("{base}/items/{}", items[0].id))
        .acting_as(&joey)
        .await
        .assert_redirect();
    app.delete(format!("{base}/categories/{}", category.id))
        .acting_as(&joey)
        .await
        .assert_redirect();
    assert!(Task::find(items[0].id).await?.is_none() && ListCategory::find(category.id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn actions_stay_within_their_own_list(app: Application) -> laravel::Result<()> {
    let (joey, _) = member("Joey").await;
    let (buur, _) = member("Buur").await;
    let (mine, _) = checklist(&app, &joey, "Mijn").await;
    let mut others = Vec::new();
    for (user, name) in [(&joey, "Andere"), (&buur, "Vreemd")] {
        let (list, category) = checklist(&app, user, name).await;
        others.push(
            create!(Task {
                household_id: list.household_id,
                list_id: list.id,
                list_category_id: Some(category.id),
                title: "Afblijven",
            })
            .await?,
        );
    }
    for item in others {
        let url = format!("/lists/{}/items/{}", mine.id, item.id);
        app.post(format!("{url}/toggle"))
            .acting_as(&joey)
            .await
            .assert_not_found();
        app.delete(&url).acting_as(&joey).await.assert_not_found();
        assert!(Task::find_or_fail(item.id).await?.completed_at.is_none());
    }

    Ok(())
}

#[laravel::test]
async fn housemates_see_who_just_checked_an_item(app: Application) -> laravel::Result<()> {
    let (joey, household) = member("Joey").await;
    let sam = join(&household, "Sam").await;
    let (list, category) = checklist(&app, &joey, "Boodschappen").await;
    let mut item = create!(Task {
        household_id: household.id,
        list_id: list.id,
        list_category_id: Some(category.id),
        title: "Melk",
    })
    .await?;
    let base = format!("/lists/{}", list.id);
    app.post(format!("{base}/items/{}/toggle", item.id))
        .acting_as(&sam)
        .await
        .assert_redirect();
    app.get(&base)
        .acting_as(&joey)
        .await
        .assert_see("Afgevinkt door Sam")
        .assert_see_html(">net<")
        .assert_see_html(r#"data-poll="3000""#);
    app.get(&base).acting_as(&sam).await.assert_dont_see_html(">net<");
    update!(item {
        completed_at: Some(laravel::now().checked_sub(2.minutes())?.timestamp())
    })
    .await?;
    app.get(&base).acting_as(&joey).await.assert_dont_see_html(">net<");

    Ok(())
}

#[laravel::test]
async fn a_streak_counts_consecutive_days_until_tonight(app: Application) -> laravel::Result<()> {
    app.travel_to(crate::at("2026-10-27 12:00"));
    let (joey, household) = member("Joey").await;
    let list = household.tasks_list().await?;
    let task = create!(Task {
        household_id: household.id,
        list_id: list.id,
        title: "Afwas"
    })
    .await?;
    assert_eq!(hero::streak(joey.id, household.id).await?, 0);
    for (days_ago, expected) in [(1, 1), (2, 2), (4, 2), (0, 3)] {
        create!(TaskCompletion {
            household_id: household.id,
            task_id: task.id,
            completed_by: joey.id,
            completed_at: laravel::now().checked_sub(days_ago.days())?,
        })
        .await?;
        assert_eq!(hero::streak(joey.id, household.id).await?, expected);
    }
    app.get("/lijstjes")
        .acting_as(&joey)
        .await
        .assert_see("dagen op rij")
        .assert_see("🔥");

    Ok(())
}
