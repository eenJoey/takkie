use laravel::db;
use laravel::model::{create, update};
use laravel::task;

use crate::models::{HeroClass, HeroPrestige, HouseholdMember, User, XpEvent, XpSource};
use crate::support::hero::{ClassProgress, Hero, MAX_LEVEL, XpGain, prestige_cost, rank, with_bonus};
use crate::support::push::{self, PushMessage};
use crate::support::{refused, today};

/// Waar de XP vandaan komt.
pub struct XpFor {
    pub source: XpSource,
    pub label: String,
    pub task_completion_id: Option<u64>,
    pub recipe_id: Option<u64>,
}

pub async fn award_xp(
    user_id: u64,
    household_id: u64,
    class: HeroClass,
    base: u32,
    reason: XpFor,
) -> laravel::Result<XpGain> {
    let before = Hero::of(user_id, household_id).await?.get(class);
    let amount = with_bonus(base, before.prestige);
    create!(XpEvent {
        household_id,
        user_id,
        hero_class: class,
        amount,
        source: reason.source,
        task_completion_id: reason.task_completion_id,
        recipe_id: reason.recipe_id,
        label: Some(reason.label),
        date: today::date()?,
        created_at: Some(laravel::now()),
    })
    .await?;

    Ok(XpGain {
        amount,
        before,
        after: Hero::of(user_id, household_id).await?.get(class),
    })
}

pub async fn prestige(user: &User, household_id: u64, class: HeroClass) -> laravel::Result<ClassProgress> {
    let progress = db::transaction(async |_| {
        if HouseholdMember::lock(user.id, household_id).await?.is_none() {
            return Err(refused("Je hoort niet bij dit huishouden"));
        }
        if !Hero::of(user.id, household_id).await?.get(class).is_maxed() {
            return Err(refused(format!("Prestige kan pas op level {MAX_LEVEL}")));
        }
        let mut row = HeroPrestige::first_or_create(
            HeroPrestige::household_id.eq(household_id)
                & HeroPrestige::user_id.eq(user.id)
                & HeroPrestige::hero_class.eq(class),
            create!(HeroPrestige { .. }),
        )
        .await?;
        let next = row.prestige + 1;
        update!(row { prestige: next, xp_spent += prestige_cost() }).await?;

        Ok(Hero::of(user.id, household_id).await?.get(class))
    })
    .await?;

    // pushmeldingen los van het antwoord, zodat de knop niet wacht op de pushdiensten
    let user = user.clone();
    task::background(async move { notify_prestige(&user, household_id, progress).await.map(drop) })?;

    Ok(progress)
}

pub async fn notify_prestige(user: &User, household_id: u64, progress: ClassProgress) -> laravel::Result<usize> {
    let rank = rank(progress.prestige)
        .map(|rank| format!("{} {} ", rank.emoji, rank.label))
        .unwrap_or_default();
    let message = PushMessage {
        title: "Takkie — prestige! ⭐",
        body: format!("{} is nu {rank}{}!", user.name, progress.class.label()),
        tag: "takkie-hero".to_owned(),
        url: "/held".to_owned(),
        ttl: 86_400,
        urgency: "low",
    };
    let members = HouseholdMember::query()
        .filter(HouseholdMember::household_id.eq(household_id) & HouseholdMember::user_id.ne(user.id))
        .pluck(HouseholdMember::user_id)
        .await?;
    let mut sent = 0;
    for member in members {
        if push::can_receive(member).await? {
            push::send(member, &message).await?;
            sent += 1;
        }
    }

    Ok(sent)
}
