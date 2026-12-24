use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::prelude::*;

use crate::http::Member;
use crate::http::handlers::{
    auth, avatars, google, hero, households, invites, lists, notifications, profile, recipes, rewards, tasks, today,
    week_menu,
};
use crate::http::middleware::ensure_has_household;

pub fn routes(route: &mut Router) {
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", auth::show_login);
        route.post("/login", auth::login);
        route.post("/register", auth::register);
        route.get("/forgot-password", auth::show_forgot_password);
        route.post("/forgot-password", auth::send_reset_link);
        route.get("/reset-password/{token}", auth::show_reset_password);
        route.post("/reset-password", auth::reset_password);
        route.get("/auth/google/redirect", google::redirect);
        route.get("/auth/google/callback", google::callback);
    });

    // ook uitgelogd
    route.get("/recipes/discover", recipes::discover);
    route.get("/recipes/{slug}", recipes::show);
    route.get("/invite/{code}", invites::show);
    route.post("/invite/{code}", invites::accept);

    route.middleware(Authenticate).group(|route| {
        route.post("/logout", auth::logout);
        route.get("/onboarding", households::onboarding);
        route.post("/onboarding/household", households::store_first);
        route.post("/onboarding/join", households::join);

        route.middleware(ensure_has_household).group(|route| {
            route.get("/", home);
            route.get("/dashboard", today::show);

            route.get("/lijstjes", lists::index);
            route.post("/lijstjes", lists::store);
            route.get("/lists/{list}", lists::show);
            route.delete("/lists/{list}", lists::destroy);
            route.post("/lists/{list}/categories", lists::store_category);
            route.delete("/lists/{list}/categories/{category}", lists::destroy_category);
            route.post("/lists/{list}/categories/{category}/items", lists::store_items);
            route.post("/lists/{list}/items/{item}/toggle", lists::toggle_item);
            route.delete("/lists/{list}/items/{item}", lists::destroy_item);

            route.get("/taken", tasks::index);
            route.post("/taken", tasks::store);
            route.get("/taken/klasse", tasks::suggest_class);
            route.put("/taken/{task}", tasks::update);
            route.delete("/taken/{task}", tasks::destroy);
            route.post("/taken/{task}/complete", tasks::complete);

            route.get("/rewards", rewards::index);
            route.post("/rewards", rewards::store);
            route.post("/rewards/{reward}/redeem", rewards::redeem);
            route.delete("/rewards/{reward}", rewards::destroy);

            route.get("/weekmenu", week_menu::show);
            route.post("/weekmenu/{date}", week_menu::store);
            route.delete("/weekmenu/{date}", week_menu::destroy);
            route.post("/weekmenu/{date}/kok", week_menu::choose_cook);

            route.get("/recipes", recipes::index);
            route.post("/recipes", recipes::store);
            route.get("/recipes/create", recipes::create);
            route.get("/recipes/naar-takkie", recipes::send_to_takkie);
            route.post("/recipes/import", recipes::import);
            route.post("/recipes/import-schema", recipes::import_schema);
            route.get("/recipes/{slug}/edit", recipes::edit);
            route.put("/recipes/{slug}", recipes::update);
            route.delete("/recipes/{slug}", recipes::destroy);
            route.post("/recipes/{slug}/copy", recipes::copy);
            route.post("/recipes/{slug}/items/{item}/toggle", recipes::toggle_item);
            route.post("/recipes/{slug}/reset", recipes::reset_items);
            route.post("/recipes/{slug}/update/accept", recipes::accept_update);
            route.post("/recipes/{slug}/update/dismiss", recipes::dismiss_update);

            route.get("/household", households::show);
            route.post("/household", households::store);
            route.post("/household/switch", households::switch);
            route.post("/household/invites", households::invite);
            route.post("/household/leave", households::leave);

            route.get("/profiel", profile::show);
            route.post("/profiel/naam", profile::update_name);
            route.post("/profiel/foto", profile::update_photo);
            route.post("/profiel/start", profile::update_start_page);
            route.post("/profiel/kleuren", profile::update_theme);
            route.post("/profiel/meldingen", notifications::update);
            route.delete("/profiel/meldingen/apparaat", notifications::destroy_device);

            route.get("/held", hero::show);
            route.post("/held/koken", hero::cook);
            route.post("/held/prestige/{class}", hero::prestige);

            route.get("/avatars/{user}", avatars::show);
        });
    });
}

/// Start: naar het gekozen starttabblad. Inloggen, onboarding en de PWA komen hier binnen.
#[laravel::auth::page(home)]
async fn home(member: Member, session: Session) -> Redirect {
    session.reflash();

    Redirect::to(member.user.preferred_start_page().path())
}
