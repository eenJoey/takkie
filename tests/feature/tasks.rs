use app::actions;
use app::models::*;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::civil::Date;

use crate::{at, balance, join, member, toast, user};

async fn task(household: &Household, title: &str, kind: RecurrenceType, interval: u16, due: &str) -> Task {
    let list = household.tasks_list().await.unwrap();
    create!(Task {
        household_id: household.id,
        list_id: list.id,
        title,
        points: 10u32,
        recurrence_type: kind,
        recurrence_interval: interval,
        due_date: Some(due.parse::<Date>().unwrap()),
    })
    .await
    .unwrap()
}

async fn due(task: &Task) -> String {
    Task::find_or_fail(task.id).await.unwrap().due_date.unwrap().to_string()
}

const TODAY: &str = "2026-10-27";

#[laravel::test]
async fn the_board_groups_tasks_and_restores_a_missing_list(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2026-10-27 10:00"));
    let (joey, household) = member("Joey").await;
    household.tasks_list().await?.delete().await?;
    app.get("/taken")
        .acting_as(&joey)
        .await
        .assert_ok()
        .assert_see("Nog geen taken");
    task(&household, "Stofzuigen", RecurrenceType::Weekly, 1, TODAY).await;
    task(&household, "Planten water", RecurrenceType::Daily, 2, TODAY).await;
    app.get("/taken").acting_as(&joey).await.assert_see_in_order(&[
        "Dagelijks",
        "Planten water",
        "Elke 2d",
        "Wekelijks",
        "Stofzuigen",
        "Elke 1w",
    ]);
    assert_eq!(
        TodoList::query()
            .filter(TodoList::kind.eq(ListType::Tasks))
            .count()
            .await?,
        1
    );

    Ok(())
}

#[laravel::test]
async fn tasks_are_created_and_edited_with_the_form(app: Application) -> laravel::Result<()> {
    let (joey, _) = member("Joey").await;
    let id = joey.id.to_string();
    let form = |title: &'static str, assigned: &str, class: &'static str| {
        [
            ("title", title.to_owned()),
            ("points", "10".to_owned()),
            ("due_date", TODAY.to_owned()),
            ("recurrence_type", "weekly".to_owned()),
            ("recurrence_interval", "2".to_owned()),
            ("hero_class", class.to_owned()),
            ("assigned_to", assigned.to_owned()),
        ]
    };
    app.post("/taken")
        .form(form("Badkamer poetsen", &id, "cleaner"))
        .acting_as(&joey)
        .await
        .assert_session_has("flash.toast", toast("success", "Taak aangemaakt"));
    let created = Task::query().first().await?.unwrap();
    assert_eq!(
        (created.recurrence_type, created.recurrence_interval),
        (RecurrenceType::Weekly, 2)
    );
    assert_eq!(
        (created.assigned_to, created.hero_class),
        (Some(joey.id), Some(HeroClass::Cleaner))
    );

    let url = format!("/taken/{}", created.id);
    app.put(&url)
        .form(form("Badkamer", "", ""))
        .acting_as(&joey)
        .await
        .assert_session_has("flash.toast", toast("success", "Taak bijgewerkt"));
    let edited = Task::find_or_fail(created.id).await?;
    assert_eq!(
        (edited.title.as_str(), edited.assigned_to, edited.hero_class),
        ("Badkamer", None, None)
    );

    let stranger = user("Vreemde").await.id.to_string();
    let send = |form: [(&'static str, String); 7]| app.post("/taken").from("/taken").form(form).acting_as(&joey);
    send(form("", "", ""))
        .await
        .assert_redirect_back_with_errors(&["title"]);
    send(form("Iets", &stranger, ""))
        .await
        .assert_redirect_back_with_errors(&["assigned_to"]);
    send(form("Iets", "", "wizard"))
        .await
        .assert_redirect_back_with_errors(&["hero_class"]);
    assert_eq!(Task::query().count().await?, 1);
    app.get("/taken/klasse?title=Gras+maaien")
        .acting_as(&joey)
        .await
        .assert_see("gardener");

    app.delete(&url).acting_as(&joey).await.assert_redirect();
    assert_eq!(Task::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn completing_awards_points_once(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2026-10-27 10:00"));
    let (joey, household) = member("Joey").await;
    let once = task(&household, "Afwassen", RecurrenceType::Once, 1, TODAY).await;
    let url = format!("/taken/{}/complete", once.id);
    app.post(&url)
        .acting_as(&joey)
        .await
        .assert_session_has("flash.toast", toast("success", "🎉 +10 punten!"))
        .assert_session_has("flash.confetti", true);
    app.post(&url)
        .acting_as(&joey)
        .await
        .assert_session_has("flash.confetti", false);
    assert_eq!(balance(&joey, &household).await, 10);
    assert_eq!(TaskCompletion::query().count().await?, 1);
    app.get("/taken").acting_as(&joey).await.assert_dont_see("Afwassen");

    Ok(())
}

#[laravel::test]
async fn recurring_tasks_keep_their_schedule(app: Application) -> laravel::Result<()> {
    use RecurrenceType::{Daily, Monthly, Weekly};
    app.travel_to(at("2026-10-27 10:00")); // een dinsdag
    let (joey, household) = member("Joey").await;
    for (kind, interval, from, next) in [
        (Daily, 2, "2026-10-27", "2026-10-29"),
        (Weekly, 1, "2026-10-27", "2026-11-03"),
        (Monthly, 1, "2026-10-31", "2026-11-30"),
        // te laat: één keer doen en daarna weer in het schema
        (Daily, 3, "2026-10-20", "2026-10-29"),
        (Daily, 1, "2026-10-20", "2026-10-28"),
        (Weekly, 1, "2026-10-19", "2026-11-02"),
        (Monthly, 1, "2026-01-31", "2026-10-31"),
    ] {
        let task = task(&household, "Taak", kind, interval, from).await;
        actions::complete_task(&joey, task.id).await?;
        assert_eq!(due(&task).await, next, "{kind:?} per {interval} vanaf {from}");
    }
    assert_eq!(balance(&joey, &household).await, 70);

    Ok(())
}

#[laravel::test]
async fn points_go_to_who_completes_and_only_for_own_tasks(app: Application) -> laravel::Result<()> {
    let (joey, household) = member("Joey").await;
    let (_, foreign) = member("Buur").await;
    let sanne = join(&household, "Sanne").await;
    let own = task(&household, "Afwassen", RecurrenceType::Once, 1, TODAY).await;
    actions::complete_task(&sanne, own.id).await?;
    assert_eq!(
        (balance(&sanne, &household).await, balance(&joey, &household).await),
        (10, 0)
    );

    let theirs = task(&foreign, "Niet van jou", RecurrenceType::Once, 1, TODAY).await;
    app.post(format!("/taken/{}/complete", theirs.id))
        .acting_as(&joey)
        .await
        .assert_not_found();
    app.delete(format!("/taken/{}", theirs.id))
        .acting_as(&joey)
        .await
        .assert_not_found();
    assert!(actions::complete_task(&joey, theirs.id).await.is_err());

    // een boodschap levert nooit punten op
    let list = create!(TodoList {
        household_id: household.id,
        name: "Boodschappen",
        kind: ListType::Checklist
    })
    .await?;
    let milk = create!(Task {
        household_id: household.id,
        list_id: list.id,
        title: "Melk",
        points: 50u32
    })
    .await?;
    app.post(format!("/taken/{}/complete", milk.id))
        .acting_as(&joey)
        .await
        .assert_not_found();
    assert!(actions::complete_task(&joey, milk.id).await.is_err());
    assert_eq!(balance(&joey, &household).await, 0);

    Ok(())
}

#[laravel::test]
async fn today_shows_what_is_due_and_projects_recurrences(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2026-10-27 10:00"));
    let (joey, household) = member("Joey").await;
    task(&household, "Vandaag doen", RecurrenceType::Once, 1, TODAY).await;
    task(&household, "Vergeten taak", RecurrenceType::Once, 1, "2026-10-24").await;
    task(&household, "Volgende week", RecurrenceType::Once, 1, "2026-11-03").await;
    task(&household, "Planten water", RecurrenceType::Daily, 2, TODAY).await;
    app.get("/dashboard")
        .acting_as(&joey)
        .await
        .assert_see("Goedemorgen")
        .assert_see("Vandaag doen")
        .assert_see("Te laat — stond op 24 okt")
        .assert_dont_see("Volgende week");
    app.get("/dashboard?dag=1")
        .acting_as(&joey)
        .await
        .assert_see("Morgen")
        .assert_see("Vergeten taak")
        .assert_dont_see("Planten water");
    app.get("/dashboard?dag=2")
        .acting_as(&joey)
        .await
        .assert_see("Planten water")
        .assert_see("Gepland (herhaling)")
        .assert_see("Terug naar vandaag");

    // 23:30 UTC is in Amsterdam al de volgende dag
    app.travel_to(at("2026-10-28 00:30"));
    task(&household, "Morgen in UTC", RecurrenceType::Once, 1, "2026-10-28").await;
    app.get("/dashboard").acting_as(&joey).await.assert_see("Morgen in UTC");

    Ok(())
}
