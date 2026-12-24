use laravel::db::seeder;
use laravel::model::create;

use crate::actions;
use crate::models::{CategoryColor, ListCategory, ListType, Task, TodoList, User};

/// Alleen voor lokaal/TEST: één testgebruiker met één huishouden en een voorbeeldlijst.
#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    let user = create!(User {
        name: "Test User",
        email: "test@example.com",
        password: "password",
        email_verified_at: laravel::now(),
    })
    .await?;
    let household = actions::create_household(&user, "Testhuishouden").await?;

    let list = create!(TodoList {
        household_id: household.id,
        name: "Boodschappen",
        kind: ListType::Checklist,
        created_by: Some(user.id),
    })
    .await?;
    let category = create!(ListCategory {
        household_id: household.id,
        list_id: list.id,
        name: "Supermarkt",
        color: CategoryColor::Mint,
    })
    .await?;
    for title in ["Melk", "Brood", "Appels"] {
        create!(Task {
            household_id: household.id,
            list_id: list.id,
            list_category_id: Some(category.id),
            title,
            created_by: Some(user.id),
        })
        .await?;
    }

    Ok(())
}
