use app::actions;
use app::models::*;
use laravel::model::{create, update};
use laravel::testing::prelude::*;

use crate::{balance, join, member, toast};

async fn reward(household: &Household, title: &str, cost_points: u32) -> Reward {
    create!(Reward {
        household_id: household.id,
        title,
        cost_points,
        icon: Some("🎮".to_owned())
    })
    .await
    .unwrap()
}

async fn set_balance(user: &User, household: &Household, points: i32) {
    let mut membership = HouseholdMember::of(user.id, household.id).await.unwrap().unwrap();
    update!(membership { points_balance: points }).await.unwrap();
}

#[laravel::test]
async fn rewards_are_created_with_a_known_icon_and_sorted_by_cost(app: Application) -> laravel::Result<()> {
    let (joey, household) = member("Joey").await;
    reward(&household, "Pizza", 200).await;
    let send = |icon: &'static str| {
        app.post("/rewards")
            .from("/rewards")
            .form([("title", "Film kiezen"), ("cost_points", "30"), ("icon", icon)])
            .acting_as(&joey)
    };
    send("🎬")
        .await
        .assert_session_has("flash.toast", toast("success", "Beloning aangemaakt"));
    send("<script>").await.assert_redirect_back_with_errors(&["icon"]);
    assert_eq!(Reward::query().count().await?, 2);
    app.get("/rewards").acting_as(&joey).await.assert_see_in_order(&[
        "Beloningen",
        "🎬",
        "Film kiezen",
        "Pizza",
        "Scorebord",
    ]);

    Ok(())
}

#[laravel::test]
async fn redeeming_deducts_points_and_needs_enough(app: Application) -> laravel::Result<()> {
    let (joey, household) = member("Joey").await;
    set_balance(&joey, &household, 80).await;
    let gaming = reward(&household, "1 uur gamen", 50).await;
    let url = format!("/rewards/{}/redeem", gaming.id);
    app.post(&url)
        .acting_as(&joey)
        .await
        .assert_session_has("flash.toast", toast("success", "Beloning ingewisseld! 🎁"));
    app.post(&url).acting_as(&joey).await.assert_session_has(
        "flash.toast",
        toast("error", "Onvoldoende punten om deze beloning in te wisselen"),
    );
    assert_eq!(balance(&joey, &household).await, 30);
    app.get("/rewards")
        .acting_as(&joey)
        .await
        .assert_see("Te duur")
        .assert_see("Jouw recente inwisselingen")
        .assert_see("-50");

    app.delete(format!("/rewards/{}", gaming.id))
        .acting_as(&joey)
        .await
        .assert_redirect();
    assert_eq!(
        (Reward::query().count().await?, RewardRedemption::query().count().await?),
        (0, 0)
    );

    Ok(())
}

#[laravel::test]
async fn rewards_of_another_household_are_off_limits(app: Application) -> laravel::Result<()> {
    let (joey, _) = member("Joey").await;
    let (_, foreign) = member("Buur").await;
    let theirs = reward(&foreign, "Niet van jou", 0).await;
    app.get("/rewards")
        .acting_as(&joey)
        .await
        .assert_dont_see("Niet van jou");
    app.post(format!("/rewards/{}/redeem", theirs.id))
        .acting_as(&joey)
        .await
        .assert_not_found();
    app.delete(format!("/rewards/{}", theirs.id))
        .acting_as(&joey)
        .await
        .assert_not_found();
    assert!(Reward::find(theirs.id).await?.is_some());

    Ok(())
}

#[laravel::test]
async fn the_scoreboard_ranks_and_history_is_personal(app: Application) -> laravel::Result<()> {
    let (joey, household) = member("Joey").await;
    let sanne = join(&household, "Sanne").await;
    let tim = join(&household, "Tim").await;
    set_balance(&joey, &household, 32).await;
    set_balance(&sanne, &household, 91).await;
    set_balance(&tim, &household, 5).await;
    let mine = reward(&household, "Mijn beloning", 1).await;
    let hers = reward(&household, "Haar beloning", 1).await;
    for _ in 0..12 {
        actions::redeem_reward(&joey, &mine).await?;
    }
    actions::redeem_reward(&sanne, &hers).await?;
    hers.delete().await?;
    let page = app.get("/rewards").acting_as(&joey).await;
    page.assert_see_in_order(&["Scorebord", "🥇", "Sanne", "🥈", "Joey", "(jij)", "🥉", "Tim"]);
    // tien keer in de geschiedenis en één keer als beloning
    assert_eq!(page.text().matches("Mijn beloning").count(), 11);

    Ok(())
}
