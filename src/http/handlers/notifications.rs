use laravel::auth::Authenticated;
use laravel::db::Json as JsonColumn;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::models::{NotificationSetting, PushSubscription, User};
use crate::support::today::TIMEZONE;

#[laravel::input]
#[validate(authenticated)]
pub struct Settings {
    enabled: bool,
    #[validate(
        required,
        max_items(5),
        each(required, regex(r"\A([01]\d|2[0-3]):[0-5]\d\z").message("Vul een geldige tijd in (uu:mm)"))
    )]
    times: Vec<String>,
    only_assigned: bool,
    timezone: String,
    /// Alleen bij aanzetten: de browser gaf toestemming en maakte een abonnement.
    subscription: Option<Subscription>,
}

#[laravel::input]
pub struct Subscription {
    #[validate(required)]
    endpoint: String,
    keys: Keys,
    content_encoding: Option<String>,
}

#[laravel::input]
pub struct Keys {
    p256dh: String,
    auth: String,
}

pub async fn update(user: Authenticated<User>, Valid(form): Valid<Settings>) -> laravel::Result<Json<Value>> {
    if let Some(subscription) = form.subscription {
        subscribe(user.id, subscription).await?;
    }
    let mut times: Vec<String> = Vec::new();
    for time in form.times {
        if !times.contains(&time) {
            times.push(time);
        }
    }
    let known = laravel::now().in_tz(&form.timezone).is_ok();
    let timezone = if known { form.timezone } else { TIMEZONE.to_owned() };
    let (enabled, only_assigned) = (form.enabled, form.only_assigned);
    match NotificationSetting::first_where(NotificationSetting::user_id.eq(user.id)).await? {
        Some(mut settings) => {
            update!(settings {
                enabled,
                times: JsonColumn(times.clone()),
                only_assigned,
                timezone
            })
            .await?;
        }
        None => {
            create!(NotificationSetting {
                user_id: user.id,
                enabled,
                times: JsonColumn(times.clone()),
                only_assigned,
                timezone,
            })
            .await?;
        }
    }

    Ok(Json(json!({ "times": times })))
}

async fn subscribe(user_id: u64, subscription: Subscription) -> laravel::Result<()> {
    let endpoint = subscription.endpoint;
    if !endpoint.starts_with("https://") || endpoint.len() > 500 {
        invalid!(subscription => "Meldingen konden niet worden aangezet");
    }
    let encoding = subscription
        .content_encoding
        .filter(|encoding| encoding == "aesgcm" || encoding == "aes128gcm")
        .unwrap_or_else(|| "aes128gcm".to_owned());
    let (public_key, auth_token) = (Some(subscription.keys.p256dh), Some(subscription.keys.auth));

    // een apparaat hoort bij wie het laatst inlogde
    if let Some(existing) = PushSubscription::first_where(PushSubscription::endpoint.eq(&endpoint)).await? {
        existing.delete().await?;
    }
    create!(PushSubscription {
        subscribable_type: PushSubscription::USER,
        subscribable_id: user_id,
        endpoint,
        public_key,
        auth_token,
        content_encoding: Some(encoding),
    })
    .await?;

    Ok(())
}

#[laravel::input]
#[validate(authenticated)]
pub struct Device {
    #[validate(required)]
    endpoint: String,
}

/// Alleen dit apparaat afmelden; de instellingen blijven staan.
pub async fn destroy_device(user: Authenticated<User>, Valid(form): Valid<Device>) -> laravel::Result<Json<Value>> {
    for subscription in PushSubscription::of(user.id).await? {
        if subscription.endpoint == form.endpoint {
            subscription.delete().await?;
        }
    }

    Ok(Json(json!({})))
}
