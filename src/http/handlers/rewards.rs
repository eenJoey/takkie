use laravel::model::create;
use laravel::prelude::*;
use laravel::view::View;
use serde_json::{Value, json};

use crate::actions;
use crate::http::Member;
use crate::models::{REWARD_ICONS, Reward, RewardRedemption};
use crate::support::flash::{Flash, refusal};
use crate::support::today::TIMEZONE;

pub async fn index(member: Member) -> laravel::Result<View> {
    let rewards = Reward::query()
        .filter(Reward::household_id.eq(member.household.id) & Reward::archived.eq(false))
        .order_by(Reward::cost_points)
        .order_by(Reward::id)
        .get()
        .await?;
    let mut members = member.household.members().await?;
    members.sort_by_key(|m| (std::cmp::Reverse(m.points_balance), m.user.name.to_lowercase()));
    let balance = members
        .iter()
        .find(|m| m.user_id == member.user.id)
        .map_or(0, |m| m.points_balance);
    let leaderboard: Vec<Value> = members
        .iter()
        .map(|m| json!({ "user": m.user.card(), "points": m.points_balance }))
        .collect();

    let history = RewardRedemption::query()
        .filter(RewardRedemption::household_id.eq(member.household.id))
        .filter(RewardRedemption::redeemed_by.eq(member.user.id))
        .with(RewardRedemption::reward)
        .order_by(RewardRedemption::redeemed_at.desc())
        .order_by(RewardRedemption::id.desc())
        .limit(10)
        .get()
        .await?;
    let history = history
        .iter()
        .map(|redemption| {
            let at = redemption.redeemed_at.in_tz(TIMEZONE)?;
            Ok(json!({
                "icon": redemption.reward.icon,
                "title": redemption.reward.title,
                "date": format!("{}-{}-{}", at.day(), at.month(), at.year()),
                "points": redemption.points_spent,
            }))
        })
        .collect::<laravel::Result<Vec<Value>>>()?;

    Ok(view(
        "rewards",
        data! { rewards, balance, leaderboard, history, icons => REWARD_ICONS },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreReward {
    #[validate(required, max_length(120), label = "titel")]
    title: String,
    #[validate(max_length(2000), label = "beschrijving")]
    description: Option<String>,
    #[validate(required, max_value(100_000), label = "punten kosten")]
    cost_points: u32,
    #[validate(required, one_of(["🎁", "🎮", "🍿", "🍕", "🍦", "🛍️", "🎬", "💤", "📱", "🚲", "💰", "⚽"]), label = "icoon")]
    icon: String,
}

pub async fn store(member: Member, Valid(form): Valid<StoreReward>) -> laravel::Result<Redirect> {
    create!(Reward {
        household_id: member.household.id,
        title: form.title,
        description: form.description,
        cost_points: form.cost_points,
        icon: Some(form.icon),
        created_by: Some(member.user.id),
    })
    .await?;

    Ok(Flash::success("Beloning aangemaakt").back())
}

pub async fn redeem(member: Member, Params(id): Params<u64>) -> laravel::Result<Redirect> {
    let reward = find(&member, id).await?;

    match actions::redeem_reward(&member.user, &reward).await {
        Ok(_) => Ok(Flash::success("Beloning ingewisseld! 🎁").back()),
        Err(error) => refusal(error),
    }
}

/// De inwisselingen van deze beloning gaan mee.
pub async fn destroy(member: Member, Params(id): Params<u64>) -> laravel::Result<Redirect> {
    find(&member, id).await?.delete().await?;

    Ok(Redirect::back())
}

async fn find(member: &Member, id: u64) -> laravel::Result<Reward> {
    Reward::first_where(Reward::id.eq(id) & Reward::household_id.eq(member.household.id))
        .await?
        .or_abort(404)
}
