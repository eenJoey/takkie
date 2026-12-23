use laravel::db::Json;
use laravel::model::model;
use laravel::time::{Timestamp, ZonedDateTime};

use crate::support::today::TIMEZONE;

#[model]
pub struct NotificationSetting {
    pub id: u64,
    pub user_id: u64,
    #[default]
    pub enabled: bool,
    pub times: Json<Vec<String>>,
    #[default]
    pub timezone: String,
    #[default]
    pub only_assigned: bool,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl NotificationSetting {
    pub const MAX_TIMES: usize = 5;

    pub fn local(&self, now: Timestamp) -> laravel::Result<ZonedDateTime> {
        Ok(now.in_tz(&self.timezone).or_else(|_| now.in_tz(TIMEZONE))?)
    }

    /// De taak draait elk kwartier: een tijd hoort bij het kwartier dat erop volgt.
    pub fn matches_slot(&self, now: Timestamp) -> laravel::Result<bool> {
        let local = self.local(now)?;
        let minutes = i32::from(local.hour()) * 60 + i32::from(local.minute());

        Ok(self.times.iter().any(|time| {
            let Some((hour, minute)) = time.split_once(':') else {
                return false;
            };
            let (Ok(hour), Ok(minute)) = (hour.parse::<i32>(), minute.parse::<i32>()) else {
                return false;
            };
            (0..15).contains(&(minutes - (hour * 60 + minute)))
        }))
    }
}

#[model]
pub struct PushSubscription {
    pub id: u64,
    pub subscribable_type: String,
    pub subscribable_id: u64,
    pub endpoint: String,
    pub public_key: Option<String>,
    pub auth_token: Option<String>,
    pub content_encoding: Option<String>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl PushSubscription {
    /// De PHP-app bewaarde de klassenaam; die blijft staan zodat bestaande aanmeldingen werken.
    pub const USER: &str = r"App\Models\User";

    pub async fn of(user_id: u64) -> laravel::Result<Vec<Self>> {
        Self::query()
            .filter(Self::subscribable_type.eq(Self::USER) & Self::subscribable_id.eq(user_id))
            .get()
            .await
    }
}
