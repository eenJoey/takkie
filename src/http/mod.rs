pub mod handlers;
pub mod middleware;

use laravel::auth::Authenticated;
use laravel::axum::extract::FromRequestParts;
use laravel::axum::http::request::Parts;

use crate::models::{Household, User};

/// De ingelogde gebruiker met het huidige huishouden. Handlers filteren altijd op dit huishouden.
pub struct Member {
    pub user: User,
    pub household: Household,
}

impl<S: Send + Sync> FromRequestParts<S> for Member {
    type Rejection = laravel::Error;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> laravel::Result<Self> {
        let Authenticated(user) =
            <Authenticated<User> as FromRequestParts<S>>::from_request_parts(parts, state).await?;
        // zonder huishouden stuurt EnsureHasHousehold al door naar /onboarding
        let household = user.current_household().await?.ok_or_else(|| laravel::abort(403))?;

        Ok(Self { user, household })
    }
}
