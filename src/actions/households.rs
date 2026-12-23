use laravel::db;
use laravel::model::{create, update};

use crate::models::{Household, HouseholdInvite, HouseholdRole, User};
use crate::support::refused;

pub async fn create_household(user: &User, name: &str) -> laravel::Result<Household> {
    db::transaction(async |_| {
        let household = create!(Household { name: name.trim() }).await?;
        household.add_member(user, HouseholdRole::Owner).await?;
        let mut list = household.tasks_list().await?;
        update!(list {
            created_by: Some(user.id)
        })
        .await?;
        switch_to(user, household.id).await?;

        Ok(household)
    })
    .await
}

pub async fn accept_invite(user: &User, input: &str) -> laravel::Result<Household> {
    let code = extract_code(input);
    if code.chars().count() < HouseholdInvite::MIN_CODE_LENGTH {
        return Err(refused("Ongeldige uitnodiging"));
    }

    db::transaction(async |_| {
        // op slot: één code werkt voor één persoon
        let invite = HouseholdInvite::query()
            .filter(HouseholdInvite::code.eq(code))
            .lock_for_update()
            .first()
            .await?;
        let Some(mut invite) = invite else {
            return Err(refused("Ongeldige uitnodiging"));
        };
        if invite.accepted {
            return Err(refused("Uitnodiging al gebruikt"));
        }
        if invite.expires_at < laravel::now().timestamp() {
            return Err(refused("Uitnodiging is verlopen"));
        }
        let household = Household::find_or_fail(invite.household_id).await?;
        household.add_member(user, HouseholdRole::Member).await?;
        update!(invite { accepted: true }).await?;
        switch_to(user, household.id).await?;

        Ok(household)
    })
    .await
}

async fn switch_to(user: &User, household_id: u64) -> laravel::Result<()> {
    update!(User::query().filter(User::id.eq(user.id)) { current_household_id: Some(household_id) }).await?;

    Ok(())
}

/// Een code, of een geplakte uitnodigingslink.
pub fn extract_code(input: &str) -> &str {
    let input = input.trim();
    match input.trim_end_matches('/').rsplit_once("/invite/") {
        Some((_, code)) => code,
        None => input,
    }
}
