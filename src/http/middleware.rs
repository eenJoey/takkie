use laravel::auth::{Auth, Authenticated};
use laravel::cookie::Cookie;
use laravel::http::{Next, Request, Response, middleware};
use laravel::model::update;
use laravel::prelude::*;
use laravel::view;
use serde_json::{Value, json};

use crate::models::{HouseholdMember, StartPage, User};
use crate::support::hero;

/// Cookie die resources/js/app.js zet als Takkie als app (standalone) draait.
pub const PWA_COOKIE: &str = "takkie_pwa";
const REMEMBER_COOKIE: &str = "remember_web";
const PWA_DAYS: i32 = 400;
const BROWSER_DAYS: i32 = 30;

/// Zorgt dat er een huidig huishouden is en onthoudt de keuze op de gebruiker.
#[middleware]
pub async fn ensure_has_household(
    Authenticated(mut user): Authenticated<User>,
    session: Session,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let Some(household) = user.current_household().await? else {
        // melding van de vorige stap (bijv. "Account aangemaakt!") meenemen
        session.reflash();
        return Ok(Redirect::to("/onboarding").into_response());
    };
    if user.current_household_id != Some(household.id) {
        update!(user {
            current_household_id: Some(household.id)
        })
        .await?;
    }

    Ok(next.run(request).await)
}

/// Bij elk bezoek blijft wie ingelogd is langer ingelogd: 400 dagen in de app, 30 dagen in de browser.
#[middleware]
pub async fn keep_signed_in(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    let is_page = request.method().as_str() == "GET";
    let user = if is_page { auth.user().await? } else { None };
    let Some(user) = user else {
        return Ok(next.run(request).await);
    };

    let days = if request.cookie(PWA_COOKIE).is_some() {
        PWA_DAYS
    } else {
        BROWSER_DAYS
    };
    let renewed = request
        .cookie(REMEMBER_COOKIE)
        .and_then(|cookie| renew(&cookie, &user, days));
    if renewed.is_none() {
        // geen of een verouderd cookie (bijv. uitgelogd op een ander apparaat): een nieuw maken
        auth.login(&user).remember(true).await?;
    }
    let response = next.run(request).await;

    Ok(match renewed {
        // inloggen of uitloggen tijdens dit verzoek gaat voor
        Some(value) if auth.check().await? => {
            response.with_cookie(Cookie::new(REMEMBER_COOKIE, value).max_age(days.days()))
        }
        _ => response,
    })
}

fn renew(cookie: &str, user: &User, days: i32) -> Option<String> {
    let mut cookie: Value = serde_json::from_str(cookie).ok()?;
    let token = user.remember_token.as_ref()?;
    if cookie["id"] != json!(user.id) || cookie["token"] != json!(token.as_str()) {
        return None;
    }
    cookie["expires"] = json!(laravel::now().timestamp().as_second() + i64::from(days) * 86_400);

    Some(cookie.to_string())
}

/// Gegevens voor de layout: navigatie, huishoudens, punten en streak.
#[middleware]
pub async fn share_layout(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    let path = request.path().to_owned();
    if request.method().as_str() != "GET" || path.starts_with("/avatars/") {
        return Ok(next.run(request).await);
    }
    let Some(user) = auth.user().await? else {
        return Ok(next.run(request).await);
    };

    let theme = user.preferred_theme();
    view::share("me", user.card());
    view::share("theme", theme);
    view::share("theme_color", theme.meta_color());

    if let Some(household) = user.current_household().await? {
        let households: Vec<Value> = user
            .memberships()
            .await?
            .iter()
            .map(|membership| json!({ "id": membership.household_id, "name": membership.household.name }))
            .collect();
        let points = HouseholdMember::of(user.id, household.id)
            .await?
            .map_or(0, |member| member.points_balance);
        let nav: Vec<Value> = StartPage::ALL
            .into_iter()
            .map(|page| {
                json!({
                    "label": page.label(),
                    "path": page.path(),
                    "icon": page.icon(),
                    "active": page.is_active(&path),
                    "bottom": page.in_bottom_nav(),
                })
            })
            .collect();

        view::share("household", json!({ "id": household.id, "name": household.name }));
        view::share("households", households);
        view::share("points", points);
        view::share("streak", hero::streak(user.id, household.id).await?);
        view::share("nav", nav);
    }

    Ok(next.run(request).await)
}
