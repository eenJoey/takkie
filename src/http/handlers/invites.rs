use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::view::View;

use crate::actions;
use crate::models::{HouseholdInvite, User};
use crate::support::flash::{Flash, refusal};

/// Ook uitgelogd te bekijken; toont alleen de naam van het huishouden.
pub async fn show(Params(code): Params<String>) -> laravel::Result<View> {
    let invited_to = HouseholdInvite::find_open_by_code(&code)
        .await?
        .map(|invite| invite.household.name.clone());

    Ok(view("invite", data! { code, invited_to }))
}

pub async fn accept(auth: Auth<User>, Params(code): Params<String>) -> laravel::Result<Redirect> {
    let Some(user) = auth.user().await? else {
        return Ok(Redirect::to("/login"));
    };

    match actions::accept_invite(&user, &code).await {
        Ok(_) => Ok(Flash::success("Je bent toegevoegd!").to("/")),
        Err(error) => refusal(error),
    }
}
