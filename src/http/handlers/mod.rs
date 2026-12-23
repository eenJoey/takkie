pub mod auth;
pub mod avatars;
pub mod google;
pub mod hero;
pub mod households;
pub mod invites;
pub mod lists;
pub mod notifications;
pub mod profile;
pub mod recipes;
pub mod rewards;
pub mod tasks;
pub mod today;
pub mod week_menu;

#[laravel::query]
pub struct Search {
    #[default]
    pub q: String,
}
