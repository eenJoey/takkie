use laravel::auth::Authenticated;
use laravel::http::UploadedFile;
use laravel::model::update;
use laravel::prelude::*;
use laravel::storage;
use laravel::view::View;
use serde_json::{Value, json};

use crate::http::Member;
use crate::models::{NotificationSetting, StartPage, Theme, User};
use crate::support::flash::Flash;
use crate::support::hero::Hero;
use crate::support::push::Vapid;

pub async fn show(member: Member) -> laravel::Result<View> {
    let Member { user, household } = member;
    let settings = NotificationSetting::first_where(NotificationSetting::user_id.eq(user.id)).await?;
    let times = settings
        .as_ref()
        .map(|s| s.times.0.clone())
        .filter(|times| !times.is_empty());
    let notifications = json!({
        "vapidPublicKey": laravel::config().section::<Vapid>().public_key.clone().unwrap_or_default(),
        "enabled": settings.as_ref().is_some_and(|s| s.enabled),
        "times": times.unwrap_or_else(|| vec!["08:00".to_owned()]),
        "onlyAssigned": settings.as_ref().is_some_and(|s| s.only_assigned),
        "max": NotificationSetting::MAX_TIMES,
    });
    let start_pages: Vec<Value> = StartPage::ALL
        .into_iter()
        .map(|page| json!({ "value": page, "label": page.label(), "selected": page == user.preferred_start_page() }))
        .collect();

    Ok(view(
        "profile",
        data! {
            email => &user.email,
            hero_level => Hero::of(user.id, household.id).await?.level(),
            start_pages,
            themes => Theme::ALL,
            notifications,
        },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateName {
    #[validate(
        required.message("Vul een naam in"),
        max_length(60).message("Naam mag maximaal 60 tekens zijn")
    )]
    name: String,
}

pub async fn update_name(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<UpdateName>,
) -> laravel::Result<Redirect> {
    update!(user { name: form.name }).await?;

    Ok(Flash::success("Naam opgeslagen").back())
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdatePhoto {
    #[validate(
        required,
        mimes("image/jpeg", "image/png", "image/webp").message("Alleen JPG, PNG of WebP"),
        max_kilobytes(5120).message("Afbeelding mag maximaal 5 MB zijn")
    )]
    photo: UploadedFile,
}

pub async fn update_photo(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<UpdatePhoto>,
) -> laravel::Result<Redirect> {
    let extension = form.photo.extension().unwrap_or("jpg").to_owned();
    let name = format!("avatar-{}.{extension}", laravel::now().timestamp().as_millisecond());
    let path = form.photo.store_as(format!("avatars/{}", user.id), name).await?;
    let old = user.avatar.clone();
    update!(user {
        avatar: Some(path.to_string())
    })
    .await?;
    if let Some(old) = old.filter(|old| !old.starts_with("http") && Some(old) != user.avatar.as_ref()) {
        storage::delete(&old).await?;
    }

    Ok(Flash::success("Profielfoto bijgewerkt").back())
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateStartPage {
    start_page: StartPage,
}

pub async fn update_start_page(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<UpdateStartPage>,
) -> laravel::Result<Redirect> {
    update!(user {
        start_page: Some(form.start_page)
    })
    .await?;

    Ok(Flash::success(format!("Takkie start voortaan op {}", form.start_page.label())).back())
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateTheme {
    theme: Theme,
}

pub async fn update_theme(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<UpdateTheme>,
) -> laravel::Result<Redirect> {
    update!(user {
        theme: Some(form.theme)
    })
    .await?;

    Ok(Redirect::back())
}
