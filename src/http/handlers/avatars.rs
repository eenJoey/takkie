use laravel::auth::Authenticated;
use laravel::http::Response;
use laravel::prelude::*;
use laravel::storage;

use crate::models::User;

/// Profielfoto's staan op de private disk; alleen jijzelf en huisgenoten mogen ze zien.
pub async fn show(me: Authenticated<User>, Params(id): Params<u64>) -> laravel::Result<Response> {
    laravel::abort_unless(me.shares_household_with(id).await?, 404)?;
    let avatar = User::find(id).await?.and_then(|user| user.avatar).or_abort(404)?;
    laravel::abort_if(avatar.starts_with("http"), 404)?;

    Ok(storage::response(&avatar)?
        .into_response()
        .with_header("cache-control", "private, max-age=86400"))
}
