use std::collections::HashMap;

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::models::{Recipe, RecipeIngredient, RecipeTag, User};
use crate::support::push::{self, PushMessage};

pub async fn copy_public_recipe(user: &User, source: &Recipe, household_id: u64) -> laravel::Result<Recipe> {
    let allowed = source.is_public() && source.household_id != household_id && user.is_member_of(household_id).await?;
    laravel::abort_unless(allowed, 403)?;

    db::transaction(async |_| {
        let existing =
            Recipe::first_where(Recipe::household_id.eq(household_id) & Recipe::source_recipe_id.eq(source.id)).await?;
        if let Some(existing) = existing {
            return Ok(existing);
        }
        let copy = create!(Recipe {
            household_id,
            created_by: Some(user.id),
            source_recipe_id: Some(source.id),
            title: &source.title,
            slug: Recipe::unique_slug(&source.title).await?,
            instructions: source.instructions.clone(),
            servings: source.servings,
            copied_at: Some(laravel::now()),
            source_synced_at: source.content_changed_at,
        })
        .await?;
        copy_parts(source, &copy, HashMap::new()).await?;

        Ok(copy)
    })
    .await
}

/// Nieuwe versie van de bron overnemen; vinkjes blijven staan bij ingrediënten die gelijk zijn.
pub async fn accept_update(mut copy: Recipe) -> laravel::Result<()> {
    let source = pending_source(&copy).await?;

    db::transaction(async |_| {
        update!(copy {
            title: source.title.clone(),
            instructions: source.instructions.clone(),
            servings: source.servings,
            source_synced_at: source.content_changed_at,
        })
        .await?;

        let mut checked: HashMap<String, Vec<bool>> = HashMap::new();
        for ingredient in copy.ordered_ingredients().await? {
            checked.entry(ingredient.text).or_default().push(ingredient.is_checked);
        }
        copy.ingredients().delete().await?;
        copy.tags().delete().await?;
        copy_parts(&source, &copy, checked).await
    })
    .await
}

pub async fn dismiss_update(mut copy: Recipe) -> laravel::Result<()> {
    let source = pending_source(&copy).await?;
    update!(copy {
        source_synced_at: source.content_changed_at
    })
    .await?;

    Ok(())
}

async fn pending_source(copy: &Recipe) -> laravel::Result<Recipe> {
    copy.source()
        .await?
        .filter(|source| copy.has_update_from(Some(source)))
        .or_abort(409)
}

async fn copy_parts(source: &Recipe, copy: &Recipe, mut checked: HashMap<String, Vec<bool>>) -> laravel::Result<()> {
    for ingredient in source.ordered_ingredients().await? {
        let is_checked = checked
            .get_mut(&ingredient.text)
            .filter(|states| !states.is_empty())
            .is_some_and(|states| states.remove(0));
        create!(RecipeIngredient {
            household_id: copy.household_id,
            recipe_id: copy.id,
            text: ingredient.text,
            is_checked,
        })
        .await?;
    }
    for tag in source.ordered_tags().await? {
        create!(RecipeTag {
            household_id: copy.household_id,
            recipe_id: copy.id,
            name: tag.name,
            slug: tag.slug
        })
        .await?;
    }

    Ok(())
}

/// Iedereen met een kopie van een openbaar recept laten weten dat het is aangepast.
pub async fn notify_recipe_copies(source: &Recipe, editor_id: u64) -> laravel::Result<usize> {
    if !source.is_public() {
        return Ok(0);
    }
    let copies = Recipe::query()
        .filter(Recipe::source_recipe_id.eq(source.id) & Recipe::created_by.is_not_null())
        .with(Recipe::creator)
        .get()
        .await?;
    let mut sent = 0;
    for copy in copies {
        let Some(user) = copy.creator.as_ref().filter(|user| user.id != editor_id) else {
            continue;
        };
        if !user.is_member_of(copy.household_id).await? || !push::can_receive(user.id).await? {
            continue;
        }
        push::send(
            user.id,
            &PushMessage {
                title: "Takkie — recept aangepast",
                body: format!("„{}” is aangepast. Wil je de nieuwe versie overnemen?", source.title),
                // per kopie één melding: een nieuwe wijziging vervangt de vorige
                tag: format!("takkie-recipe-{}", copy.id),
                url: format!("/recipes/{}", copy.slug),
                ttl: 86_400,
                urgency: "low",
            },
        )
        .await?;
        sent += 1;
    }

    Ok(sent)
}
