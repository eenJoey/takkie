use app::actions;
use app::models::*;
use laravel::model::update;
use laravel::testing::prelude::*;

use crate::{join, member, toast, user};

#[laravel::test]
async fn onboarding_creates_a_household_with_a_tasks_list(app: Application) -> laravel::Result<()> {
    let joey = user("Joey").await;
    app.post("/onboarding/household")
        .form([("name", "Familie Jansen")])
        .acting_as(&joey)
        .await
        .assert_redirect_to("/")
        .assert_session_has("flash.toast", toast("success", "Huishouden aangemaakt!"));
    let joey = User::find_or_fail(joey.id).await?;
    let household = joey.current_household().await?.unwrap();
    assert_eq!(joey.current_household_id, Some(household.id));
    assert!(joey.is_owner_of(household.id).await?);
    let lists = TodoList::all().await?;
    assert_eq!(
        (lists.len(), lists[0].name.as_str(), lists[0].kind),
        (1, "Huishoudtaken", ListType::Tasks)
    );
    app.get("/onboarding").acting_as(&joey).await.assert_redirect_to("/");

    Ok(())
}

#[laravel::test]
async fn a_code_or_link_lets_someone_join(app: Application) -> laravel::Result<()> {
    let (joey, household) = member("Joey").await;
    let invite = HouseholdInvite::issue(household.id, joey.id, None).await?;
    let sam = user("Sam").await;
    app.post("/onboarding/join")
        .form([("code", format!("  http://localhost/invite/{}  ", invite.code))])
        .acting_as(&sam)
        .await
        .assert_redirect_to("/");
    assert!(sam.is_member_of(household.id).await? && !sam.is_owner_of(household.id).await?);
    assert_eq!(
        User::find_or_fail(sam.id).await?.current_household_id,
        Some(household.id)
    );

    Ok(())
}

#[laravel::test]
async fn bad_codes_are_refused(app: Application) -> laravel::Result<()> {
    let (joey, household) = member("Joey").await;
    let mut used = HouseholdInvite::issue(household.id, joey.id, None).await?;
    update!(used { accepted: true }).await?;
    let mut expired = HouseholdInvite::issue(household.id, joey.id, None).await?;
    update!(expired {
        expires_at: laravel::now().checked_sub(1.day())?
    })
    .await?;
    let sam = user("Sam").await;
    for (code, message) in [
        ("kort", "Ongeldige uitnodiging"),
        ("xxxxxxxxxxxxxxxxxxxx", "Ongeldige uitnodiging"),
        (used.code.as_str(), "Uitnodiging al gebruikt"),
        (expired.code.as_str(), "Uitnodiging is verlopen"),
    ] {
        app.post("/onboarding/join")
            .from("/onboarding")
            .form([("code", code)])
            .acting_as(&sam)
            .await
            .assert_redirect_to("/onboarding")
            .assert_session_has("flash.toast", toast("error", message));
    }

    Ok(())
}

#[laravel::test]
async fn the_invite_page_works_once(app: Application) -> laravel::Result<()> {
    let (joey, household) = member("Joey").await;
    let invite = HouseholdInvite::issue(household.id, joey.id, None).await?;
    let url = format!("/invite/{}", invite.code);
    app.get(&url)
        .await
        .assert_ok()
        .assert_see("Huis van Joey")
        .assert_see("Eerst inloggen");
    app.post(&url).await.assert_redirect_to("/login");
    let sam = user("Sam").await;
    app.get(&url).acting_as(&sam).await.assert_see("Accepteren");
    app.post(&url)
        .acting_as(&sam)
        .await
        .assert_redirect_to("/")
        .assert_session_has("flash.toast", toast("success", "Je bent toegevoegd!"));
    assert!(sam.is_member_of(household.id).await?);
    app.get(&url)
        .await
        .assert_ok()
        .assert_see("Uitnodiging niet gevonden of verlopen.");

    Ok(())
}

#[laravel::test]
async fn accepting_as_a_member_keeps_the_role(_app: Application) -> laravel::Result<()> {
    let (joey, household) = member("Joey").await;
    let invite = HouseholdInvite::issue(household.id, joey.id, None).await?;
    actions::accept_invite(&joey, &invite.code).await?;
    assert!(joey.is_owner_of(household.id).await?);

    Ok(())
}

#[laravel::test]
async fn only_the_owner_manages_invites(app: Application) -> laravel::Result<()> {
    let (joey, household) = member("Joey").await;
    let sanne = join(&household, "Sanne").await;
    app.post("/household/invites")
        .from("/household")
        .acting_as(&joey)
        .await
        .assert_session_has("flash.toast", toast("success", "Uitnodiging aangemaakt"));
    app.post("/household/invites")
        .from("/household")
        .form([("email", "oma@voorbeeld.nl")])
        .acting_as(&joey)
        .await
        .assert_redirect_to("/household");
    let invites = HouseholdInvite::query().order_by(HouseholdInvite::id).get().await?;
    assert_eq!(invites.len(), 2);
    assert_eq!(invites[1].email.as_deref(), Some("oma@voorbeeld.nl"));
    app.get("/household")
        .acting_as(&joey)
        .await
        .assert_see("2 leden")
        .assert_see("Sanne")
        .assert_see("(jij)")
        .assert_see(&format!("/invite/{}", invites[0].code));

    app.get("/household")
        .acting_as(&sanne)
        .await
        .assert_dont_see("Uitnodigingen")
        .assert_see("Huishouden verlaten");
    app.post("/household/invites")
        .acting_as(&sanne)
        .await
        .assert_forbidden();
    assert_eq!(HouseholdInvite::query().count().await?, 2);

    Ok(())
}

#[laravel::test]
async fn a_member_can_leave_but_the_owner_cannot(app: Application) -> laravel::Result<()> {
    let (joey, household) = member("Joey").await;
    let sanne = join(&household, "Sanne").await;
    app.post("/household/leave").acting_as(&joey).await.assert_forbidden();
    app.post("/household/leave")
        .acting_as(&sanne)
        .await
        .assert_redirect_to("/");
    assert!(joey.is_member_of(household.id).await? && !sanne.is_member_of(household.id).await?);

    Ok(())
}

#[laravel::test]
async fn switching_changes_what_you_see_and_refuses_strangers(app: Application) -> laravel::Result<()> {
    let (joey, first) = member("Joey").await;
    let (_, foreign) = member("Buur").await;
    app.post("/household")
        .form([("name", "Vakantiehuis")])
        .acting_as(&joey)
        .await
        .assert_redirect_to("/household");
    let joey = User::find_or_fail(joey.id).await?;
    assert_ne!(joey.current_household_id, Some(first.id));
    app.post("/lijstjes")
        .form([("name", "Zwemspullen")])
        .acting_as(&joey)
        .await
        .assert_redirect();
    app.get("/lijstjes")
        .acting_as(&joey)
        .await
        .assert_see("Zwemspullen")
        .assert_see("Huis van Joey")
        .assert_dont_see("Huis van Buur");

    let switch = |id: u64| {
        app.post("/household/switch")
            .form([("household_id", id)])
            .acting_as(&joey)
    };
    switch(first.id).from("/lists/1").await.assert_redirect_to("/lijstjes");
    switch(foreign.id).await.assert_not_found();
    let joey = User::find_or_fail(joey.id).await?;
    assert_eq!(joey.current_household_id, Some(first.id));
    app.get("/lijstjes")
        .acting_as(&joey)
        .await
        .assert_dont_see("Zwemspullen");

    Ok(())
}
