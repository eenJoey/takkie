use laravel::model::{BelongsTo, HasMany, model};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use laravel::{db, str::Str};
use serde::{Deserialize, Serialize};

use super::User;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum RecipeVisibility {
    Private,
    Public,
}

#[model]
pub struct Recipe {
    pub id: u64,
    pub household_id: u64,
    pub created_by: Option<u64>,
    pub source_recipe_id: Option<u64>,
    pub title: String,
    pub slug: String,
    pub instructions: Option<String>,
    pub servings: Option<u8>,
    #[default]
    pub visibility: RecipeVisibility,
    pub published_at: Option<Timestamp>,
    pub content_changed_at: Option<Timestamp>,
    pub copied_at: Option<Timestamp>,
    pub source_synced_at: Option<Timestamp>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
    #[belongs_to(foreign_key = "created_by")]
    pub creator: BelongsTo<Option<User>>,
    #[has_many]
    pub ingredients: HasMany<RecipeIngredient>,
    #[has_many]
    pub tags: HasMany<RecipeTag>,
}

impl Recipe {
    pub const RESERVED_SLUGS: [&str; 3] = ["create", "discover", "naar-takkie"];

    pub fn is_copy(&self) -> bool {
        self.copied_at.is_some()
    }

    pub fn is_public(&self) -> bool {
        self.visibility == RecipeVisibility::Public
    }

    pub async fn source(&self) -> laravel::Result<Option<Recipe>> {
        match self.source_recipe_id {
            Some(id) => Recipe::find(id).await,
            None => Ok(None),
        }
    }

    pub fn has_update_from(&self, source: Option<&Recipe>) -> bool {
        let Some(source) = source.filter(|source| self.is_copy() && source.is_public()) else {
            return false;
        };

        source
            .content_changed_at
            .is_some_and(|changed| self.source_synced_at.is_none_or(|synced| changed > synced))
    }

    pub async fn ordered_ingredients(&self) -> laravel::Result<Vec<RecipeIngredient>> {
        self.ingredients().order_by(RecipeIngredient::id).get().await
    }

    pub async fn ordered_tags(&self) -> laravel::Result<Vec<RecipeTag>> {
        self.tags().order_by(RecipeTag::name).get().await
    }

    pub fn matches(term: &str) -> Option<db::Condition> {
        let term = term.trim();
        if term.is_empty() {
            return None;
        }

        Some(
            Self::title.contains(term)
                | Self::ingredients.exists_where(RecipeIngredient::text.contains(term))
                | Self::tags.exists_where(RecipeTag::slug.eq(slugify(term))),
        )
    }

    pub async fn unique_slug(title: &str) -> laravel::Result<String> {
        let mut base = slugify(title);
        if base.is_empty() {
            base = "recept".to_owned();
        }
        if Self::RESERVED_SLUGS.contains(&base.as_str()) {
            base.push_str("-recept");
        }
        let mut slug = base.clone();
        let mut counter = 2;
        while Self::query().filter(Self::slug.eq(&slug)).exists().await? {
            slug = format!("{base}-{counter}");
            counter += 1;
        }

        Ok(slug)
    }
}

pub fn slugify(text: &str) -> String {
    text.ascii().slug()
}

#[model]
pub struct RecipeIngredient {
    pub id: u64,
    pub household_id: u64,
    pub recipe_id: u64,
    pub text: String,
    #[default]
    pub is_checked: bool,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

#[model]
pub struct RecipeTag {
    pub id: u64,
    pub household_id: u64,
    pub recipe_id: u64,
    pub name: String,
    pub slug: String,
}

#[model]
pub struct MealPlanEntry {
    pub id: u64,
    pub household_id: u64,
    pub date: Date,
    pub recipe_id: Option<u64>,
    pub title: String,
    pub cook_id: Option<u64>,
    pub created_by: Option<u64>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
    #[belongs_to]
    pub recipe: BelongsTo<Option<Recipe>>,
    /// Wie uit het huishouden die dag kookt.
    #[belongs_to(foreign_key = "cook_id")]
    pub cook: BelongsTo<Option<User>>,
}
