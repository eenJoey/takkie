use laravel::auth::{Auth, Passwords};
use laravel::hash::Password;
use laravel::model::create;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::view::View;

use crate::models::User;
use crate::support::flash::Flash;

#[laravel::auth::page(login)]
pub async fn show_login() -> View {
    view("auth.login", data! {})
}

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(required, email, label = "e-mailadres")]
    email: String,
    #[validate(required, label = "wachtwoord")]
    password: Password,
}

pub async fn login(auth: Auth<User>, Valid(form): Valid<Login>) -> laravel::Result<Redirect> {
    auth.attempt(&form.email, &form.password)
        .remember(true)
        .throttle(Limit::per_minute(5))
        .await?;

    Ok(Redirect::to("/"))
}

#[laravel::input]
#[validate(anyone)]
pub struct Register {
    #[validate(max_length(255), label = "naam")]
    name: Option<String>,
    #[transform(lowercase)]
    #[validate(
        required,
        email,
        max_length(255),
        unique(User::email).message("Er bestaat al een account met dit e-mailadres."),
        label = "e-mailadres"
    )]
    email: String,
    #[validate(required, password(min = 6), label = "wachtwoord")]
    password: Password,
}

pub async fn register(auth: Auth<User>, Valid(form): Valid<Register>) -> laravel::Result<Redirect> {
    let user = create!(User {
        name: form.name.as_deref().unwrap_or_else(|| before_at(&form.email)),
        email: &form.email,
        password: &form.password,
        email_verified_at: laravel::now(),
    })
    .await?;
    auth.login(&user).remember(true).await?;

    Ok(Flash::success("Account aangemaakt!").to("/"))
}

pub fn before_at(email: &str) -> &str {
    email.split('@').next().unwrap_or(email)
}

pub async fn logout(auth: Auth<User>) -> laravel::Result<Redirect> {
    auth.logout().await?;

    Ok(Redirect::to("/login"))
}

pub async fn show_forgot_password() -> View {
    view("auth.forgot-password", data! {})
}

#[laravel::input]
#[validate(anyone)]
pub struct ForgotPassword {
    #[transform(lowercase)]
    #[validate(required, email, label = "e-mailadres")]
    email: String,
}

/// Altijd dezelfde melding, zodat niet uitlekt of er een account met dit adres bestaat.
pub async fn send_reset_link(
    passwords: Passwords<User>,
    Valid(form): Valid<ForgotPassword>,
) -> laravel::Result<Redirect> {
    // telt per adres, ook als er geen account is: anders verraadt de melding wie er een account heeft
    let key = format!("password-reset:{}", form.email);
    if rate_limit::attempt(&key, Limit::per_minute(1)).await?.is_err() {
        return Ok(Flash::error("Even geduld voordat je het opnieuw probeert.").back());
    }
    passwords.send_reset_link(&form.email).await?;

    Ok(Redirect::back().with("sent", true))
}

#[laravel::query]
pub struct ResetLink {
    #[default]
    email: String,
}

#[laravel::auth::page(reset_password)]
pub async fn show_reset_password(Params(token): Params<String>, Query(ResetLink { email }): Query<ResetLink>) -> View {
    view("auth.reset-password", data! { token, email })
}

#[laravel::input]
#[validate(anyone)]
pub struct ResetPassword {
    #[validate(required)]
    token: String,
    #[transform(lowercase)]
    #[validate(required, email, label = "e-mailadres")]
    email: String,
    #[validate(required, password(min = 6), label = "wachtwoord")]
    password: Password,
}

pub async fn reset_password(
    passwords: Passwords<User>,
    auth: Auth<User>,
    Valid(form): Valid<ResetPassword>,
) -> laravel::Result<Redirect> {
    let user = passwords.reset(&form.email, &form.token, &form.password).await?;
    auth.login(&user).remember(true).await?;

    Ok(Flash::success("Wachtwoord aangepast!").to("/"))
}
