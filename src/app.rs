use laravel::config::mail::MailerConfig;
use laravel::cookie::EncryptCookies;
use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::TokenMismatch;
use laravel::prelude::*;
use laravel::{Application, model};

use crate::http::middleware::{PWA_COOKIE, keep_signed_in, share_layout};
use crate::models::User;
use crate::routes;
use crate::support::flash::Flash;
use crate::support::smtp::{Smtp, SmtpConfig};

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_config(|config, _| {
            config.mail.add_mailer("smtp", MailerConfig::custom("smtp"));
        })
        .with_services(|app| {
            app.mail().extend("smtp", async |app, _| {
                let url = app.config().section::<SmtpConfig>().url.clone();
                Smtp::from_url(url.as_deref().unwrap_or_default())
            });
        })
        .with_auth(|auth, _| {
            // keep_signed_in verlengt dit bij elk bezoek
            auth.session::<model::Users<User>>().remember_for(30.days());
        })
        .with_middleware(|middleware, _| {
            // achter de proxy van Coolify draait HTTPS; zonder dit worden links http://
            middleware.trust_proxies(["*"]);
            middleware.replace(EncryptCookies::except([PWA_COOKIE]));
            middleware.web(|web| {
                web.append(keep_signed_in);
                web.append(share_layout);
            });
        })
        .with_errors(|errors, _| {
            // sessie verlopen terwijl een formulier openstond: het onthoud-cookie logt weer in
            errors.render(|_: &TokenMismatch, request, _| {
                (!request.expects_json()).then(|| {
                    Flash::error("De pagina was verlopen, probeer het nog eens")
                        .back()
                        .status(303)
                })
            });
        })
        .with_routing(|routing, _| {
            routing.web(routes::web::routes).health("/up");
        })
}

pub fn create() -> Application {
    configure().create()
}
