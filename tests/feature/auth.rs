use app::http::middleware::PWA_COOKIE;
use app::models::{TodoList, User};
use laravel::auth::ResetPasswordEmail;
use laravel::auth::social::{self, Provider};
use laravel::mail;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::Value;

use crate::{member, toast, user};

const LOGIN: [(&str, &str); 3] = [
    ("_form", "login"),
    ("email", "joey@voorbeeld.nl"),
    ("password", "geheim1"),
];

#[laravel::test]
async fn sign_up_creates_an_account_and_logs_in(app: Application) -> laravel::Result<()> {
    app.get("/login")
        .await
        .assert_ok()
        .assert_see("Account maken")
        .assert_see("Doorgaan met Google");
    let response = app
        .post("/register")
        .form([("email", "Nieuw@Voorbeeld.nl"), ("password", "geheim1")])
        .await;
    response
        .assert_redirect_to("/")
        .assert_session_has("flash.toast", toast("success", "Account aangemaakt!"));
    let user = User::query().first().await?.unwrap();
    assert_eq!(
        (user.name.as_str(), user.email.as_str()),
        ("nieuw", "nieuw@voorbeeld.nl")
    );
    assert!(user.email_verified_at.is_some() && user.remember_token.is_some());
    response.assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn sign_up_rejects_a_short_password_and_a_known_email(app: Application) -> laravel::Result<()> {
    user("Joey").await;
    app.post("/register")
        .from("/login")
        .form([
            ("_form", "register"),
            ("email", "kort@voorbeeld.nl"),
            ("password", "12345"),
        ])
        .follow_redirects()
        .await
        .assert_see("Wachtwoord moet minimaal 6 tekens zijn.");
    app.post("/register")
        .from("/login")
        .form([
            ("_form", "register"),
            ("email", "joey@voorbeeld.nl"),
            ("password", "geheim1"),
        ])
        .follow_redirects()
        .await
        .assert_see("Er bestaat al een account met dit e-mailadres.");
    assert_eq!(User::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn login_works_refuses_wrong_passwords_and_is_throttled(app: Application) -> laravel::Result<()> {
    let joey = user("Joey").await;
    app.post("/login")
        .form(LOGIN)
        .await
        .assert_redirect_to("/")
        .assert_authenticated_as(&joey)
        .assert_cookie_present("remember_web");
    let wrong = [
        ("_form", "login"),
        ("email", "joey@voorbeeld.nl"),
        ("password", "fout123"),
    ];
    for _ in 0..5 {
        app.post("/login")
            .from("/login")
            .form(wrong)
            .follow_redirects()
            .await
            .assert_see("Onjuist e-mailadres of wachtwoord.");
    }
    app.post("/login")
        .from("/login")
        .form(LOGIN)
        .follow_redirects()
        .await
        .assert_guest()
        .assert_see("Te veel inlogpogingen.");

    Ok(())
}

#[laravel::test]
async fn logged_in_users_skip_login_and_can_log_out(app: Application) -> laravel::Result<()> {
    let joey = user("Joey").await;
    app.get("/login").acting_as(&joey).await.assert_redirect_to("/");
    app.post("/logout")
        .acting_as(&joey)
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn a_google_only_account_has_no_password_login(app: Application) -> laravel::Result<()> {
    create!(User {
        name: "Joey",
        email: "joey@voorbeeld.nl",
        google_id: Some("g".to_owned())
    })
    .await?;
    app.post("/login").from("/login").form(LOGIN).await.assert_guest();

    Ok(())
}

#[laravel::test]
async fn a_reset_link_changes_the_password_once(app: Application) -> laravel::Result<()> {
    let joey = user("Joey").await;
    let mail = mail::fake();
    // onbekend adres: zelfde antwoord, geen mail
    for email in ["onbekend@voorbeeld.nl", "joey@voorbeeld.nl"] {
        app.post("/forgot-password")
            .from("/forgot-password")
            .form([("email", email)])
            .follow_redirects()
            .await
            .assert_see("Check je inbox voor de reset link.");
        // te snel opnieuw: ook voor een onbekend adres dezelfde melding
        app.post("/forgot-password")
            .from("/forgot-password")
            .form([("email", email)])
            .await
            .assert_redirect_to("/forgot-password")
            .assert_session_has(
                "flash.toast",
                toast("error", "Even geduld voordat je het opnieuw probeert."),
            );
    }
    let sent = mail.queued::<ResetPasswordEmail>();
    assert_eq!(sent.len(), 1);
    let html = sent[0].html().unwrap();
    assert!(
        html.contains("Nieuw wachtwoord instellen") && html.contains("email=joey"),
        "{html}"
    );
    let token = sent[0].mailable().token.to_string();

    app.get(format!("/reset-password/{token}?email=joey@voorbeeld.nl"))
        .await
        .assert_ok()
        .assert_see("Nieuw wachtwoord");
    let form = |token: &str| {
        [
            ("token", token.to_owned()),
            ("email", "joey@voorbeeld.nl".to_owned()),
            ("password", "nieuw123".to_owned()),
        ]
    };
    app.post("/reset-password")
        .from("/login")
        .form(form("ongeldig"))
        .await
        .assert_guest();
    app.post("/reset-password")
        .form(form(&token))
        .await
        .assert_redirect_to("/")
        .assert_authenticated_as(&joey)
        .assert_session_has("flash.toast", toast("success", "Wachtwoord aangepast!"));
    app.post("/login")
        .form([("email", "joey@voorbeeld.nl"), ("password", "nieuw123")])
        .await
        .assert_authenticated_as(&joey);
    app.post("/reset-password")
        .from("/login")
        .form(form(&token))
        .await
        .assert_guest();

    Ok(())
}

fn google(id: &str, email: &str) -> social::User {
    social::User::fake(id).name("Joey").verified_email(email).into()
}

#[laravel::test]
async fn google_creates_an_account_or_links_an_existing_one(app: Application) -> laravel::Result<()> {
    let _google = social::fake().with(Provider::GOOGLE, google("sub-1", "Nieuw@Voorbeeld.nl"));
    app.get("/auth/google/callback").await.assert_redirect_to("/");
    let new = User::query().first().await?.unwrap();
    assert_eq!(
        (new.email.as_str(), new.google_id.as_deref()),
        ("nieuw@voorbeeld.nl", Some("sub-1"))
    );
    assert!(new.password.is_none() && new.email_verified_at.is_some() && new.remember_token.is_some());
    drop(_google);

    // op Google-id, ook als het adres inmiddels anders is
    let _google = social::fake().with(Provider::GOOGLE, google("sub-1", "anders@voorbeeld.nl"));
    app.get("/auth/google/callback").await.assert_authenticated_as(&new);
    drop(_google);

    // bestaand wachtwoordaccount: koppelen op e-mail
    let joey = user("Joey").await;
    let _google = social::fake().with(Provider::GOOGLE, google("sub-2", "joey@voorbeeld.nl"));
    app.get("/auth/google/callback").await.assert_authenticated_as(&joey);
    let joey = User::find_or_fail(joey.id).await?;
    assert_eq!(joey.google_id.as_deref(), Some("sub-2"));
    assert_eq!(User::query().count().await?, 2);

    Ok(())
}

#[laravel::test]
async fn a_refused_google_login_goes_back_with_a_message(app: Application) {
    let _google = social::fake().denied(Provider::GOOGLE);
    app.get("/auth/google/callback")
        .await
        .assert_redirect_to("/login")
        .assert_guest()
        .assert_session_has("flash.toast", toast("error", "Google login mislukt"));
}

fn days_left(cookie: &str) -> i64 {
    let cookie: Value = serde_json::from_str(cookie).unwrap();
    (cookie["expires"].as_i64().unwrap() - laravel::now().timestamp().as_second() + 3600) / 86_400
}

#[laravel::test]
async fn every_visit_keeps_you_signed_in(app: Application) -> laravel::Result<()> {
    member("Joey").await;
    let login = app.post("/login").form(LOGIN).await;
    let remember = login.cookie("remember_web").unwrap();

    // later opnieuw geopend: de sessie is weg, alleen het onthoud-cookie is er nog
    for (pwa, days) in [(false, 30), (true, 400)] {
        let mut request = app.get("/lijstjes").cookie("remember_web", &remember);
        if pwa {
            request = request.cookie(PWA_COOKIE, "1");
        }
        let response = request.await;
        response.assert_ok();
        assert_eq!(days_left(&response.cookie("remember_web").unwrap()), days);
    }
    app.get("/login").await.assert_cookie_missing("remember_web");

    // een verouderd cookie wordt vervangen zolang je ingelogd bent
    let mut joey = User::query().first().await?.unwrap();
    update!(joey { remember_token: None }).await?;
    let response = app
        .get("/lijstjes")
        .acting_as(&joey)
        .cookie("remember_web", &remember)
        .await;
    response.assert_ok();
    let renewed = response.cookie("remember_web").unwrap();
    app.get("/lijstjes").cookie("remember_web", &renewed).await.assert_ok();

    Ok(())
}

/// Uitloggen mag niet ongedaan gemaakt worden door het verlengen van het cookie.
#[laravel::test]
async fn logging_out_removes_the_remember_cookie(app: Application) -> laravel::Result<()> {
    member("Joey").await;
    let login = app.post("/login").form(LOGIN).await;
    app.post("/logout")
        .with_cookies_from(&login)
        .await
        .assert_cookie_expired("remember_web");
    let remember = login.cookie("remember_web").unwrap();
    app.get("/lijstjes")
        .cookie("remember_web", &remember)
        .await
        .assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn the_seeder_creates_a_test_account_with_a_list(app: Application) -> laravel::Result<()> {
    app::seeders::database().await?;

    app.post("/login")
        .form([("email", "test@example.com"), ("password", "password")])
        .await
        .assert_redirect_to("/");
    let user = User::query().first().await?.unwrap();
    let list = TodoList::first_where(TodoList::name.eq("Boodschappen")).await?.unwrap();
    app.get(format!("/lists/{}", list.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see("Supermarkt")
        .assert_see("Appels");

    Ok(())
}
