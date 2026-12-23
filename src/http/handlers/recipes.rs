use std::collections::{HashMap, VecDeque};

use laravel::auth::Auth;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::view::View;
use laravel::{db, task};
use serde_json::{Map, Value, json};

use super::Search;
use crate::actions;
use crate::http::Member;
use crate::models::recipe::slugify;
use crate::models::{Recipe, RecipeIngredient, RecipeTag, RecipeVisibility, User};
use crate::support::flash::Flash;
use crate::support::importer::{self, ImportedRecipe};
use crate::support::text::{limit, scale_ingredient};
use crate::support::{Refused, naar_takkie};

pub async fn index(member: Member, Query(search): Query<Search>) -> laravel::Result<View> {
    let mut query = Recipe::query().filter(Recipe::household_id.eq(member.household.id));
    if let Some(matches) = Recipe::matches(&search.q) {
        query = query.filter(matches);
    }
    let found = query
        .with(Recipe::ingredients)
        .order_by(Recipe::created_at.desc())
        .order_by(Recipe::id.desc())
        .get()
        .await?;
    let source_ids: Vec<u64> = found.iter().filter_map(|recipe| recipe.source_recipe_id).collect();
    let sources = Recipe::query().filter(Recipe::id.is_in(source_ids)).get().await?;

    let recipes: Vec<Value> = found
        .iter()
        .map(|recipe| {
            let source = sources.iter().find(|source| Some(source.id) == recipe.source_recipe_id);
            json!({
                "title": recipe.title,
                "slug": recipe.slug,
                "is_copy": recipe.is_copy(),
                "is_public": recipe.is_public(),
                "has_update": recipe.has_update_from(source),
                "items": recipe.ingredients.len(),
                "open": recipe.ingredients.iter().filter(|item| !item.is_checked).count(),
            })
        })
        .collect();

    Ok(view("recipes.index", data! { recipes, q => search.q }))
}

#[laravel::query]
pub struct Filters {
    #[default]
    q: String,
    #[default]
    tag: String,
}

/// Openbare recepten van alle huishoudens; ook zonder account.
pub async fn discover(Query(filters): Query<Filters>) -> laravel::Result<View> {
    let mut query = Recipe::query().filter(Recipe::visibility.eq(RecipeVisibility::Public));
    if let Some(matches) = Recipe::matches(&filters.q) {
        query = query.filter(matches);
    }
    let tag = slugify(&filters.tag);
    if !tag.is_empty() {
        query = query.filter(Recipe::tags.exists_where(RecipeTag::slug.eq(&tag)));
    }
    let page = query
        .with(Recipe::ingredients)
        .with(Recipe::tags)
        .order_by(Recipe::published_at.desc())
        .order_by(Recipe::id.desc())
        .paginate(20)
        .await?
        .with_query_string();
    // alleen wat openbaar is naar de pagina
    let page = page.map(|recipe| {
        json!({
            "title": recipe.title,
            "slug": recipe.slug,
            "items": recipe.ingredients.len(),
            "tags": recipe.tags.iter().map(|tag| json!({ "name": tag.name, "slug": tag.slug })).collect::<Vec<_>>(),
        })
    });

    Ok(view("recipes.discover", data! { page, q => filters.q, tag }))
}

#[laravel::query]
pub struct People {
    personen: Option<u8>,
}

/// Eén pagina voor leden en publiek. Een privé-recept geeft anderen een 404, zodat niet uitlekt dat het bestaat.
pub async fn show(
    auth: Auth<User>,
    Params(slug): Params<String>,
    Query(query): Query<People>,
) -> laravel::Result<View> {
    let recipe = Recipe::first_where(Recipe::slug.eq(&slug)).await?.or_abort(404)?;
    let user = auth.user().await?;
    let is_member = match &user {
        Some(user) => user.is_member_of(recipe.household_id).await?,
        None => false,
    };
    laravel::abort_unless(is_member || recipe.is_public(), 404)?;
    let current = match &user {
        Some(user) => user.current_household().await?.map(|household| household.id),
        None => None,
    };

    let people = recipe
        .servings
        .map(|servings| query.personen.unwrap_or(servings).clamp(1, 50));
    let factor = match (people, recipe.servings) {
        (Some(people), Some(servings)) if servings > 0 => f64::from(people) / f64::from(servings),
        _ => 1.0,
    };
    let ingredients: Vec<Value> = recipe
        .ordered_ingredients()
        .await?
        .iter()
        .map(|item| {
            // wat iemand al afvinkte is alleen voor het eigen huishouden
            json!({ "id": item.id, "text": scale_ingredient(&item.text, factor), "done": is_member && item.is_checked })
        })
        .collect();
    let tags: Vec<Value> = recipe
        .ordered_tags()
        .await?
        .iter()
        .map(|tag| json!({ "name": tag.name, "slug": tag.slug }))
        .collect();
    let source = if is_member && recipe.is_copy() {
        recipe.source().await?
    } else {
        None
    };
    let existing_copy = match current.filter(|_| !is_member) {
        Some(household_id) => {
            let copy = Recipe::household_id.eq(household_id) & Recipe::source_recipe_id.eq(recipe.id);
            Recipe::first_where(copy).await?.map(|copy| copy.slug)
        }
        None => None,
    };
    let instructions = recipe.instructions.clone().unwrap_or_default();

    Ok(view(
        "recipes.show",
        data! {
            in_app => is_member && current == Some(recipe.household_id),
            is_member,
            can_add => !is_member && current.is_some(),
            existing_copy,
            has_update => is_member && recipe.has_update_from(source.as_ref()),
            source => source.map(|source| json!({ "slug": source.slug, "is_public": source.is_public() })),
            description => limit(&instructions, 150),
            recipe => json!({
                "title": recipe.title,
                "slug": recipe.slug,
                "servings": recipe.servings,
                "instructions": instructions,
                "is_copy": recipe.is_copy(),
                "is_public": recipe.is_public(),
            }),
            people,
            ingredients,
            tags,
        },
    ))
}

pub async fn create(_: Member) -> View {
    view(
        "recipes.form",
        data! {
            recipe => None::<Value>,
            form => json!({ "title": "", "servings": null, "instructions": "", "tags": "", "items": [], "is_public": false }),
        },
    )
}

pub async fn edit(member: Member, Params(slug): Params<String>) -> laravel::Result<View> {
    let recipe = editable(&member, &slug).await?;
    let items: Vec<String> = recipe
        .ordered_ingredients()
        .await?
        .into_iter()
        .map(|item| item.text)
        .collect();
    let tags: Vec<String> = recipe.ordered_tags().await?.into_iter().map(|tag| tag.name).collect();

    Ok(view(
        "recipes.form",
        data! {
            recipe => json!({ "title": recipe.title, "slug": recipe.slug }),
            form => json!({
                "title": recipe.title,
                "servings": recipe.servings,
                "instructions": recipe.instructions,
                "tags": tags.join(", "),
                "items": items,
                "is_public": recipe.is_public(),
            }),
        },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct RecipeForm {
    #[validate(required, max_length(255), label = "naam")]
    title: String,
    #[validate(max_length(20_000), label = "instructies")]
    instructions: Option<String>,
    #[validate(min_value(1), max_value(50), label = "aantal personen")]
    servings: Option<u8>,
    #[serde(default)]
    #[validate(max_items(200), each(max_length(255)))]
    items: Vec<String>,
    #[validate(max_length(500), label = "tags")]
    tags: Option<String>,
    #[serde(default)]
    is_public: bool,
}

impl RecipeForm {
    fn visibility(&self) -> RecipeVisibility {
        if self.is_public {
            RecipeVisibility::Public
        } else {
            RecipeVisibility::Private
        }
    }
}

pub async fn store(member: Member, Valid(form): Valid<RecipeForm>) -> laravel::Result<Redirect> {
    let recipe = db::transaction(async |_| {
        let recipe = create!(Recipe {
            household_id: member.household.id,
            created_by: Some(member.user.id),
            title: &form.title,
            slug: Recipe::unique_slug(&form.title).await?,
            instructions: form.instructions.clone(),
            servings: form.servings,
            visibility: form.visibility(),
            published_at: form.is_public.then(|| laravel::now().timestamp()),
        })
        .await?;
        sync_contents(&recipe, &form).await?;

        Ok(recipe)
    })
    .await?;

    Ok(Redirect::to(format!("/recipes/{}", recipe.slug)))
}

pub async fn update(
    member: Member,
    Params(slug): Params<String>,
    Valid(form): Valid<RecipeForm>,
) -> laravel::Result<Redirect> {
    let mut recipe = editable(&member, &slug).await?;
    let changed = db::transaction(async |_| {
        let before = contents_of(&recipe).await?;
        let published = recipe
            .published_at
            .or_else(|| form.is_public.then(|| laravel::now().timestamp()));
        update!(recipe {
            title: form.title.clone(),
            instructions: form.instructions.clone(),
            servings: form.servings,
            visibility: form.visibility(),
            published_at: published,
        })
        .await?;
        sync_contents(&recipe, &form).await?;
        let changed = before != contents_of(&recipe).await?;
        if changed {
            // wie een kopie heeft, ziet dan dat er een nieuwe versie is
            update!(recipe {
                content_changed_at: laravel::now()
            })
            .await?;
        }

        Ok(changed)
    })
    .await?;

    let path = format!("/recipes/{}", recipe.slug);
    if changed {
        // opslaan wacht niet op de pushdiensten
        let editor = member.user.id;
        task::background(async move {
            actions::notify_recipe_copies(&recipe, editor).await?;
            Ok(())
        })?;
    }

    Ok(Redirect::to(&path))
}

type Contents = (String, Option<String>, Option<u8>, Vec<String>, Vec<String>);

/// Inhoud die een kopie overneemt; afvinken en zichtbaarheid tellen niet mee.
async fn contents_of(recipe: &Recipe) -> laravel::Result<Contents> {
    Ok((
        recipe.title.clone(),
        recipe.instructions.clone(),
        recipe.servings,
        recipe
            .ordered_ingredients()
            .await?
            .into_iter()
            .map(|item| item.text)
            .collect(),
        recipe.ordered_tags().await?.into_iter().map(|tag| tag.name).collect(),
    ))
}

async fn sync_contents(recipe: &Recipe, form: &RecipeForm) -> laravel::Result<()> {
    // afvinkstatus per tekst bewaren; dubbele teksten op volgorde
    let mut checked: HashMap<String, VecDeque<bool>> = HashMap::new();
    for item in recipe.ordered_ingredients().await? {
        checked.entry(item.text.clone()).or_default().push_back(item.is_checked);
        item.delete().await?;
    }
    for text in form.items.iter().filter(|text| !text.is_empty()) {
        create!(RecipeIngredient {
            household_id: recipe.household_id,
            recipe_id: recipe.id,
            text,
            is_checked: checked.get_mut(text).and_then(VecDeque::pop_front).unwrap_or(false),
        })
        .await?;
    }

    for tag in recipe.ordered_tags().await? {
        tag.delete().await?;
    }
    let mut slugs: Vec<String> = Vec::new();
    for name in form.tags.as_deref().unwrap_or_default().split(',') {
        let name = limit(name.trim(), 50);
        let slug = slugify(&name);
        if slug.is_empty() || slugs.contains(&slug) || slugs.len() == 20 {
            continue;
        }
        create!(RecipeTag {
            household_id: recipe.household_id,
            recipe_id: recipe.id,
            name,
            slug: &slug
        })
        .await?;
        slugs.push(slug);
    }

    Ok(())
}

#[laravel::input]
#[validate(authenticated)]
pub struct ImportUrl {
    #[validate(required, max_length(2000), label = "link")]
    url: String,
}

/// Vult alleen het formulier; opslaan doet de gebruiker zelf, na controleren.
pub async fn import(member: Member, Valid(form): Valid<ImportUrl>) -> laravel::Result<Response> {
    let key = format!("recipe-import:{}", member.user.id);
    if rate_limit::attempt(&key, Limit::per_minute(10)).await?.is_err() {
        return Ok(import_refused("Even wachten, probeer het zo opnieuw"));
    }

    match importer::import(&form.url).await {
        Ok(recipe) => Ok(imported(recipe, Some(&form.url))),
        Err(error) => match error.downcast_ref::<Refused>() {
            Some(Refused(message)) => Ok(import_refused(message)),
            None => Err(error),
        },
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct ImportSchema {
    recipe: Option<Map<String, Value>>,
    url: Option<String>,
}

/// "Naar Takkie": de browser van de gebruiker las het recept uit de pagina; Takkie haalt zelf niets op.
pub async fn import_schema(_: Member, Valid(form): Valid<ImportSchema>) -> Response {
    let Some(recipe) = form
        .recipe
        .filter(|recipe| recipe.get("name").is_some_and(|name| !name.is_null()))
    else {
        return import_refused("Geen recept gevonden op deze pagina");
    };
    let url = form.url.filter(|url| {
        let url = url.to_lowercase();
        url.starts_with("http://") || url.starts_with("https://")
    });

    imported(importer::from_schema(&recipe), url.as_deref())
}

fn imported(recipe: ImportedRecipe, url: Option<&str>) -> Response {
    let source = url
        .map(|url| format!("\n\nBron: {}", limit(url, 500)))
        .unwrap_or_default();

    Json(json!({
        "title": recipe.title,
        "servings": recipe.servings,
        "items": recipe.ingredients,
        "tags": recipe.tags.join(", "),
        "instructions": format!("{}{source}", recipe.instructions).trim(),
    }))
    .into_response()
}

fn import_refused(message: &str) -> Response {
    (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "message": message }))).into_response()
}

pub async fn send_to_takkie(_: Member) -> laravel::Result<View> {
    Ok(view(
        "recipes.send-to-takkie",
        data! {
            bookmarklet => naar_takkie::bookmarklet()?,
            shortcut_script => naar_takkie::shortcut_script()?,
        },
    ))
}

pub async fn toggle_item(auth: Auth<User>, Params((slug, id)): Params<(String, u64)>) -> laravel::Result<Redirect> {
    let (_, recipe) = checkable(&auth, &slug).await?;
    let mut item =
        RecipeIngredient::first_where(RecipeIngredient::id.eq(id) & RecipeIngredient::recipe_id.eq(recipe.id))
            .await?
            .or_abort(404)?;
    let checked = !item.is_checked;
    update!(item { is_checked: checked }).await?;

    Ok(Redirect::back())
}

pub async fn reset_items(auth: Auth<User>, Params(slug): Params<String>) -> laravel::Result<Redirect> {
    let (_, recipe) = checkable(&auth, &slug).await?;
    let items = RecipeIngredient::query().filter(RecipeIngredient::recipe_id.eq(recipe.id));
    update!(items { is_checked: false }).await?;

    Ok(Redirect::back())
}

pub async fn copy(member: Member, Params(slug): Params<String>) -> laravel::Result<Redirect> {
    let source = Recipe::first_where(Recipe::slug.eq(&slug)).await?.or_abort(404)?;
    // een privé-recept bestaat voor anderen niet
    laravel::abort_unless(
        source.is_public() || member.user.is_member_of(source.household_id).await?,
        404,
    )?;
    let copy = actions::copy_public_recipe(&member.user, &source, member.household.id).await?;

    Ok(Flash::success("Toegevoegd aan je recepten").to(format!("/recipes/{}", copy.slug)))
}

pub async fn accept_update(auth: Auth<User>, Params(slug): Params<String>) -> laravel::Result<Redirect> {
    let (_, recipe) = checkable(&auth, &slug).await?;
    actions::accept_update(recipe).await?;

    Ok(Flash::success("Nieuwe versie overgenomen").back())
}

pub async fn dismiss_update(auth: Auth<User>, Params(slug): Params<String>) -> laravel::Result<Redirect> {
    let (_, recipe) = checkable(&auth, &slug).await?;
    actions::dismiss_update(recipe).await?;

    Ok(Flash::success("Je houdt je eigen versie").back())
}

/// Alleen een kopie kan weg; een eigen recept niet.
pub async fn destroy(auth: Auth<User>, Params(slug): Params<String>) -> laravel::Result<Redirect> {
    let (_, recipe) = checkable(&auth, &slug).await?;
    laravel::abort_unless(recipe.is_copy(), 403)?;
    recipe.delete().await?;

    Ok(Flash::success("Verwijderd uit je recepten").to("/recipes"))
}

/// Afvinken en kopieën beheren: elk lid, ook als een ander huishouden nu gekozen is.
async fn checkable(auth: &Auth<User>, slug: &str) -> laravel::Result<(User, Recipe)> {
    let user = auth.user().await?.or_abort(403)?;
    let recipe = Recipe::first_where(Recipe::slug.eq(slug)).await?.or_abort(404)?;
    if !user.is_member_of(recipe.household_id).await? {
        return Err(laravel::abort(if recipe.is_public() { 403 } else { 404 }));
    }

    Ok((user, recipe))
}

async fn editable(member: &Member, slug: &str) -> laravel::Result<Recipe> {
    let recipe = Recipe::first_where(Recipe::slug.eq(slug) & Recipe::household_id.eq(member.household.id))
        .await?
        .or_abort(404)?;
    // een kopie is alleen-lezen
    laravel::abort_if(recipe.is_copy(), 403)?;

    Ok(recipe)
}
