use laravel::model::{BelongsTo, create, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use super::{ListType, TodoList, User};

#[model]
pub struct Household {
    pub id: u64,
    pub name: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl Household {
    /// De takenlijst van het huishouden; wordt gemaakt als die nog niet bestaat.
    pub async fn tasks_list(&self) -> laravel::Result<TodoList> {
        let list = TodoList::query()
            .filter(TodoList::household_id.eq(self.id) & TodoList::kind.eq(ListType::Tasks))
            .order_by(TodoList::id)
            .first()
            .await?;

        match list {
            Some(list) => Ok(list),
            None => {
                create!(TodoList {
                    household_id: self.id,
                    name: "Huishoudtaken",
                    kind: ListType::Tasks
                })
                .await
            }
        }
    }

    pub async fn members(&self) -> laravel::Result<Vec<HouseholdMember>> {
        HouseholdMember::query()
            .filter(HouseholdMember::household_id.eq(self.id))
            .with(HouseholdMember::user)
            .order_by(HouseholdMember::id)
            .get()
            .await
    }

    pub async fn add_member(&self, user: &User, role: HouseholdRole) -> laravel::Result<()> {
        HouseholdMember::first_or_create(
            HouseholdMember::household_id.eq(self.id) & HouseholdMember::user_id.eq(user.id),
            create!(HouseholdMember {
                role,
                joined_at: laravel::now(),
                ..
            }),
        )
        .await?;

        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum HouseholdRole {
    Owner,
    Member,
}

#[model(table = "household_user")]
pub struct HouseholdMember {
    pub id: u64,
    pub household_id: u64,
    pub user_id: u64,
    #[default]
    pub role: HouseholdRole,
    #[default]
    pub points_balance: i32,
    pub joined_at: Timestamp,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
    #[belongs_to]
    pub household: BelongsTo<Household>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl HouseholdMember {
    pub async fn of(user_id: u64, household_id: u64) -> laravel::Result<Option<Self>> {
        Self::first_where(Self::user_id.eq(user_id) & Self::household_id.eq(household_id)).await
    }

    /// Lid-rij op slot (binnen een transactie): zo telt dubbel tikken niet twee keer.
    pub async fn lock(user_id: u64, household_id: u64) -> laravel::Result<Option<Self>> {
        Self::query()
            .filter(Self::user_id.eq(user_id) & Self::household_id.eq(household_id))
            .lock_for_update()
            .first()
            .await
    }
}

#[model]
pub struct HouseholdInvite {
    pub id: u64,
    pub household_id: u64,
    pub code: String,
    pub email: Option<String>,
    pub created_by: u64,
    pub expires_at: Timestamp,
    #[default]
    pub accepted: bool,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
    #[belongs_to]
    pub household: BelongsTo<Household>,
}

impl HouseholdInvite {
    pub const MIN_CODE_LENGTH: usize = 12;

    pub async fn issue(household_id: u64, created_by: u64, email: Option<String>) -> laravel::Result<Self> {
        create!(HouseholdInvite {
            household_id,
            code: laravel::str::random(32),
            email,
            created_by,
            expires_at: laravel::now().plus(14.days()),
        })
        .await
    }

    pub async fn find_open_by_code(code: &str) -> laravel::Result<Option<Self>> {
        if code.chars().count() < Self::MIN_CODE_LENGTH {
            return Ok(None);
        }

        Self::query()
            .filter(Self::code.eq(code) & Self::accepted.eq(false) & Self::expires_at.gt(laravel::now()))
            .with(Self::household)
            .first()
            .await
    }
}
