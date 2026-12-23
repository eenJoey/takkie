use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

pub const REWARD_ICONS: [&str; 12] = ["🎁", "🎮", "🍿", "🍕", "🍦", "🛍️", "🎬", "💤", "📱", "🚲", "💰", "⚽"];

#[model]
pub struct Reward {
    pub id: u64,
    pub household_id: u64,
    pub title: String,
    pub description: Option<String>,
    pub cost_points: u32,
    pub icon: Option<String>,
    pub created_by: Option<u64>,
    #[default]
    pub archived: bool,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

#[model]
pub struct RewardRedemption {
    pub id: u64,
    pub household_id: u64,
    pub reward_id: u64,
    pub redeemed_by: u64,
    pub points_spent: u32,
    pub redeemed_at: Timestamp,
    #[belongs_to]
    pub reward: BelongsTo<Reward>,
}
