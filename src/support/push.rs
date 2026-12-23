use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::config::Section;
use laravel::http::client;
use laravel::prelude::*;
use serde_json::json;
use web_push_native::jwt_simple::algorithms::ES256KeyPair;
use web_push_native::p256::PublicKey;
use web_push_native::{Auth, WebPushBuilder};

use crate::models::{NotificationSetting, PushSubscription};

#[derive(Clone, Section)]
pub struct Vapid {
    #[env("VAPID_PUBLIC_KEY")]
    pub public_key: Option<String>,
    #[env("VAPID_PRIVATE_KEY")]
    pub private_key: Option<String>,
    #[env("VAPID_SUBJECT")]
    pub subject: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PushMessage {
    pub title: &'static str,
    pub body: String,
    pub tag: String,
    pub url: String,
    pub ttl: u64,
    pub urgency: &'static str,
}

/// Meldingen staan aan tenzij iemand ze uitzet, en er moet een apparaat zijn aangemeld.
pub async fn can_receive(user_id: u64) -> laravel::Result<bool> {
    let settings = NotificationSetting::first_where(NotificationSetting::user_id.eq(user_id)).await?;

    Ok(settings.is_none_or(|settings| settings.enabled) && !PushSubscription::of(user_id).await?.is_empty())
}

/// Stuurt naar elk apparaat van de gebruiker. Eén kapot apparaat houdt de rest niet tegen.
pub async fn send(user_id: u64, message: &PushMessage) -> laravel::Result<()> {
    for subscription in PushSubscription::of(user_id).await? {
        match send_to(&subscription, message).await {
            // de browser heeft de aanmelding ingetrokken
            Ok(404 | 410) => subscription.delete().await?,
            Ok(status) if status >= 400 => tracing::warn!(status, "Pushdienst weigert de melding"),
            Ok(_) => {}
            Err(error) => laravel::report(error),
        }
    }

    Ok(())
}

async fn send_to(subscription: &PushSubscription, message: &PushMessage) -> laravel::Result<u16> {
    let config = laravel::config().section::<Vapid>().clone();
    let private = config.private_key.as_deref().unwrap_or_default();
    let keys = ES256KeyPair::from_bytes(&decode(private)?)
        .map_err(|_| laravel::Error::msg("VAPID_PRIVATE_KEY ontbreekt of is ongeldig"))?;
    let auth = decode(subscription.auth_token.as_deref().unwrap_or_default())?;
    if auth.len() != 16 {
        return Err(laravel::Error::msg(format!(
            "Ongeldige pushaanmelding {}",
            subscription.id
        )));
    }
    let device = PublicKey::from_sec1_bytes(&decode(subscription.public_key.as_deref().unwrap_or_default())?)?;
    let payload = json!({
        "title": message.title,
        "body": message.body,
        "icon": "/icon-192.png",
        "tag": message.tag,
        "data": { "url": message.url },
    });

    let request = WebPushBuilder::new(subscription.endpoint.parse()?, device, Auth::clone_from_slice(&auth))
        .with_valid_duration(Duration::from_secs(message.ttl))
        .with_vapid(&keys, config.subject.as_deref().unwrap_or("mailto:noreply@takkie.app"))
        .build(payload.to_string())
        .map_err(|error| laravel::Error::msg(format!("Pushmelding niet te versleutelen: {error}")))?;

    let mut http = client::post(&subscription.endpoint)
        .timeout(10.seconds())
        .header("urgency", message.urgency);
    for (name, value) in request.headers() {
        if name != "content-length" && name != "content-type" {
            http = http.header(name.as_str(), value.to_str()?);
        }
    }

    Ok(http
        .body(request.into_body(), "application/octet-stream")
        .await?
        .status()
        .as_u16())
}

fn decode(value: &str) -> laravel::Result<Vec<u8>> {
    // browsers en oude sleutels gebruiken soms gewone base64 met opvulling
    Ok(URL_SAFE_NO_PAD.decode(value.trim_end_matches('=').replace('+', "-").replace('/', "_"))?)
}
