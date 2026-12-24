use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::Request;
use laravel::model::update;
use laravel::prelude::*;
use laravel::view::View;
use serde_json::{Value, json};

use crate::actions;
use crate::http::Member;
use crate::models::{HouseholdInvite, HouseholdMember, HouseholdRole, MealPlanEntry, User};
use crate::support::flash::{Flash, refusal};
use crate::support::hero;

pub async fn onboarding(user: Authenticated<User>) -> laravel::Result<Response> {
    if user.current_household().await?.is_some() {
        return Ok(Redirect::to("/").into_response());
    }

    Ok(view("onboarding", data! {}).into_response())
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreHousehold {
    #[validate(required, max_length(255), label = "naam")]
    name: String,
}

pub async fn store_first(user: Authenticated<User>, Valid(form): Valid<StoreHousehold>) -> laravel::Result<Redirect> {
    actions::create_household(&user, &form.name).await?;

    Ok(Flash::success("Huishouden aangemaakt!").to("/"))
}

#[laravel::input]
#[validate(authenticated)]
pub struct JoinHousehold {
    code: Option<String>,
}

pub async fn join(user: Authenticated<User>, Valid(form): Valid<JoinHousehold>) -> laravel::Result<Redirect> {
    let Some(code) = form.code else {
        return Ok(Redirect::back());
    };

    match actions::accept_invite(&user, &code).await {
        Ok(_) => Ok(Flash::success("Welkom in het huishouden!").to("/")),
        Err(error) => refusal(error),
    }
}

pub async fn show(member: Member) -> laravel::Result<View> {
    let Member { user, household } = member;
    let is_owner = user.is_owner_of(household.id).await?;
    let mut memberships = household.members().await?;
    memberships.sort_by_key(|membership| membership.joined_at);

    let mut members = Vec::new();
    for membership in &memberships {
        members.push(json!({
            "user": membership.user.card(),
            "email": membership.user.email,
            "is_owner": membership.role == HouseholdRole::Owner,
            "streak": hero::streak(membership.user_id, household.id).await?,
        }));
    }
    let mut invites: Vec<Value> = Vec::new();
    if is_owner {
        let open = HouseholdInvite::query()
            .filter(HouseholdInvite::household_id.eq(household.id) & HouseholdInvite::accepted.eq(false))
            .filter(HouseholdInvite::expires_at.gt(laravel::now()))
            .order_by(HouseholdInvite::id.desc())
            .get()
            .await?;
        for invite in open {
            invites.push(json!({ "id": invite.id, "url": route!(super::invites::show, &invite.code)? }));
        }
    }

    Ok(view("household", data! { members, invites, is_owner }))
}

pub async fn store(member: Member, Valid(form): Valid<StoreHousehold>) -> laravel::Result<Redirect> {
    actions::create_household(&member.user, &form.name).await?;

    Ok(Flash::success("Huishouden aangemaakt").to("/household"))
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreInvite {
    #[validate(email, max_length(255), label = "e-mailadres")]
    email: Option<String>,
}

/// Het e-mailadres wordt alleen bewaard; er gaat geen mail uit.
pub async fn invite(member: Member, Valid(form): Valid<StoreInvite>) -> laravel::Result<Redirect> {
    laravel::abort_unless(member.user.is_owner_of(member.household.id).await?, 403)?;
    HouseholdInvite::issue(member.household.id, member.user.id, form.email).await?;

    Ok(Flash::success("Uitnodiging aangemaakt").back())
}

pub async fn leave(member: Member) -> laravel::Result<Redirect> {
    let Member { mut user, household } = member;
    let membership = HouseholdMember::of(user.id, household.id).await?.or_abort(403)?;
    laravel::abort_if(membership.role == HouseholdRole::Owner, 403)?;
    db::transaction(async |_| {
        membership.delete().await?;
        // een ex-lid kookt niet meer in dit huishouden
        let cooking = MealPlanEntry::query()
            .filter(MealPlanEntry::household_id.eq(household.id) & MealPlanEntry::cook_id.eq(user.id));
        update!(cooking { cook_id: None }).await?;

        Ok(())
    })
    .await?;
    update!(user {
        current_household_id: None
    })
    .await?;

    Ok(Flash::success("Huishouden verlaten").to("/"))
}

#[laravel::input]
#[validate(authenticated)]
pub struct SwitchHousehold {
    household_id: u64,
    #[serde(default)]
    from_profile: bool,
}

/// Wisselen = ook het standaard huishouden: de keuze wordt op de gebruiker onthouden.
pub async fn switch(
    Authenticated(mut user): Authenticated<User>,
    form: laravel::validation::ValidRequest<SwitchHousehold>,
) -> laravel::Result<Redirect> {
    let memberships = user.memberships().await?;
    let chosen = memberships
        .iter()
        .find(|m| m.household_id == form.household_id)
        .or_abort(404)?;
    update!(user {
        current_household_id: Some(chosen.household_id)
    })
    .await?;

    if form.from_profile {
        return Ok(Flash::success(format!("Gewisseld naar {}", chosen.household.name)).to("/profiel"));
    }
    // een lijst van het oude huishouden bestaat hier niet
    Ok(if came_from_list(form.request()) {
        Redirect::to("/lijstjes")
    } else {
        Redirect::back()
    })
}

fn came_from_list(request: &Request) -> bool {
    request
        .header("referer")
        .is_some_and(|referer| referer.contains("/lists/"))
}
