use laravel::auth::Auth;
use laravel::auth::social::{self, Provider};
use laravel::model::{create, update};
use laravel::prelude::*;

use super::auth::before_at;
use crate::models::User;
use crate::support::flash::Flash;

pub async fn redirect() -> Redirect {
    social::redirect(Provider::GOOGLE).unwrap_or_else(|_| failed("Google login is nog niet ingesteld"))
}

pub async fn callback(auth: Auth<User>) -> laravel::Result<Redirect> {
    let profile = match social::user(Provider::GOOGLE).await {
        Ok(profile) => profile,
        Err(error) => {
            tracing::warn!(%error, "Google login mislukt");
            return Ok(failed("Google login mislukt"));
        }
    };
    let Some(user) = find_or_create(&profile).await? else {
        return Ok(failed("Google login mislukt"));
    };
    auth.login(&user).remember(true).await?;

    Ok(Redirect::to("/"))
}

/// Koppelt op Google-id, anders op een door Google bevestigd e-mailadres, anders een nieuw account.
async fn find_or_create(profile: &social::User) -> laravel::Result<Option<User>> {
    let mut user = User::first_where(User::google_id.eq(&profile.id)).await?;
    if user.is_none() {
        let Some(email) = profile.verified_email().map(str::to_lowercase) else {
            return Ok(None);
        };
        user = User::first_where(User::email.eq(&email)).await?;
        if user.is_none() {
            let name = profile.name.as_deref().filter(|name| !name.is_empty());
            let user = create!(User {
                name: name.unwrap_or_else(|| before_at(&email)),
                email: &email,
                google_id: Some(profile.id.clone()),
                avatar: profile.avatar.clone(),
                email_verified_at: laravel::now(),
            })
            .await?;
            return Ok(Some(user));
        }
    }
    if let Some(user) = &mut user {
        let google_id = user.google_id.clone().or_else(|| Some(profile.id.clone()));
        let avatar = user.avatar.clone().or_else(|| profile.avatar.clone());
        let verified = user.email_verified_at.or_else(|| Some(laravel::now().timestamp()));
        update!(user {
            google_id: google_id,
            avatar: avatar,
            email_verified_at: verified
        })
        .await?;
    }

    Ok(user)
}

fn failed(message: &str) -> Redirect {
    Flash::error(message).to("/login")
}
