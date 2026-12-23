use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::mail::Address;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};

use super::{Household, HouseholdMember, HouseholdRole};

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: Option<PasswordHash>,
    #[serde(skip)]
    pub google_id: Option<String>,
    #[serde(skip)]
    pub avatar: Option<String>,
    pub current_household_id: Option<u64>,
    pub start_page: Option<StartPage>,
    pub theme: Option<Theme>,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl User {
    pub fn preferred_start_page(&self) -> StartPage {
        self.start_page.unwrap_or(StartPage::Lists)
    }

    pub fn preferred_theme(&self) -> Theme {
        self.theme.unwrap_or(Theme::TakkieLight)
    }

    /// Huishoudens op volgorde van lid worden, met de rol en punten van deze gebruiker.
    pub async fn memberships(&self) -> laravel::Result<Vec<HouseholdMember>> {
        HouseholdMember::query()
            .filter(HouseholdMember::user_id.eq(self.id))
            .with(HouseholdMember::household)
            .order_by(HouseholdMember::joined_at)
            .order_by(HouseholdMember::id)
            .get()
            .await
    }

    pub async fn current_household(&self) -> laravel::Result<Option<Household>> {
        let mut memberships = self.memberships().await?;
        if memberships.is_empty() {
            return Ok(None);
        }
        let index = memberships
            .iter()
            .position(|m| Some(m.household_id) == self.current_household_id)
            .unwrap_or(0);

        Ok(Some((*memberships.swap_remove(index).household).clone()))
    }

    pub async fn is_member_of(&self, household_id: u64) -> laravel::Result<bool> {
        Ok(HouseholdMember::of(self.id, household_id).await?.is_some())
    }

    pub async fn is_owner_of(&self, household_id: u64) -> laravel::Result<bool> {
        Ok(HouseholdMember::of(self.id, household_id)
            .await?
            .is_some_and(|member| member.role == HouseholdRole::Owner))
    }

    pub async fn shares_household_with(&self, other_id: u64) -> laravel::Result<bool> {
        if self.id == other_id {
            return Ok(true);
        }
        let mine = HouseholdMember::query()
            .filter(HouseholdMember::user_id.eq(self.id))
            .pluck(HouseholdMember::household_id)
            .await?;

        HouseholdMember::query()
            .filter(HouseholdMember::user_id.eq(other_id))
            .filter(HouseholdMember::household_id.is_in(mine))
            .exists()
            .await
    }

    /// Google-foto's staan op internet, geüploade foto's achter `/avatars/{user}`.
    pub fn avatar_url(&self) -> Option<String> {
        let avatar = self.avatar.as_deref().filter(|avatar| !avatar.is_empty())?;
        if avatar.starts_with("http://") || avatar.starts_with("https://") {
            return Some(avatar.to_owned());
        }
        let version: String = Md5::digest(avatar).iter().map(|byte| format!("{byte:02x}")).collect();

        Some(format!("/avatars/{}?v={version}", self.id))
    }

    pub fn initial(&self) -> String {
        let name = if self.name.is_empty() { &self.email } else { &self.name };
        name.chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default()
    }

    /// Wat templates over een persoon mogen weten.
    pub fn card(&self) -> UserCard {
        UserCard {
            id: self.id,
            name: self.name.clone(),
            first_name: self.name.split(' ').next().unwrap_or_default().to_owned(),
            avatar_url: self.avatar_url(),
            initial: self.initial(),
        }
    }
}

impl From<&User> for Address {
    fn from(user: &User) -> Self {
        Address::new(&user.email).with_name(&user.name)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct UserCard {
    pub id: u64,
    pub name: String,
    pub first_name: String,
    pub avatar_url: Option<String>,
    pub initial: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum StartPage {
    Lists,
    Dashboard,
    Tasks,
    Rewards,
    Recipes,
    WeekMenu,
    Household,
}

impl StartPage {
    pub const ALL: [Self; 7] = [
        Self::Lists,
        Self::Dashboard,
        Self::Tasks,
        Self::Rewards,
        Self::Recipes,
        Self::WeekMenu,
        Self::Household,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Lists => "Lijstjes",
            Self::Dashboard => "Vandaag",
            Self::Tasks => "Taken",
            Self::Rewards => "Beloningen",
            Self::Recipes => "Recepten",
            Self::WeekMenu => "Weekmenu",
            Self::Household => "Huishouden",
        }
    }

    pub fn path(self) -> &'static str {
        match self {
            Self::Lists => "/lijstjes",
            Self::Dashboard => "/dashboard",
            Self::Tasks => "/taken",
            Self::Rewards => "/rewards",
            Self::Recipes => "/recipes",
            Self::WeekMenu => "/weekmenu",
            Self::Household => "/household",
        }
    }

    pub fn is_active(self, path: &str) -> bool {
        path == self.path()
            || match self {
                Self::Lists => path.starts_with("/lists/"),
                Self::Recipes => path.starts_with("/recipes/"),
                _ => false,
            }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Lists => "list-checks",
            Self::Dashboard => "home",
            Self::Tasks => "clipboard-check",
            Self::Rewards => "gift",
            Self::Recipes => "book-open",
            Self::WeekMenu => "calendar",
            Self::Household => "users",
        }
    }

    pub fn in_bottom_nav(self) -> bool {
        !matches!(self, Self::Tasks | Self::WeekMenu | Self::Household)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
pub enum Theme {
    #[serde(rename = "takkie-light")]
    TakkieLight,
    #[serde(rename = "takkie-dark")]
    TakkieDark,
    #[serde(rename = "babyblue-light")]
    BabyBlueLight,
    #[serde(rename = "babyblue-dark")]
    BabyBlueDark,
    #[serde(rename = "ocean-light")]
    OceanLight,
    #[serde(rename = "ocean-dark")]
    OceanDark,
    #[serde(rename = "rainforest-light")]
    RainforestLight,
    #[serde(rename = "rainforest-dark")]
    RainforestDark,
    #[serde(rename = "monokai-light")]
    MonokaiLight,
    #[serde(rename = "monokai-dark")]
    MonokaiDark,
}

impl Theme {
    pub const ALL: [Self; 10] = [
        Self::TakkieLight,
        Self::TakkieDark,
        Self::BabyBlueLight,
        Self::BabyBlueDark,
        Self::OceanLight,
        Self::OceanDark,
        Self::RainforestLight,
        Self::RainforestDark,
        Self::MonokaiLight,
        Self::MonokaiDark,
    ];

    pub fn meta_color(self) -> &'static str {
        match self {
            Self::TakkieLight => "#faf6f3",
            Self::TakkieDark => "#221c24",
            Self::BabyBlueLight => "#f4f8fc",
            Self::BabyBlueDark => "#17202b",
            Self::OceanLight => "#f2f8fa",
            Self::OceanDark => "#0b1e2d",
            Self::RainforestLight => "#f4f7f0",
            Self::RainforestDark => "#12201a",
            Self::MonokaiLight => "#faf4f2",
            Self::MonokaiDark => "#272822",
        }
    }
}
