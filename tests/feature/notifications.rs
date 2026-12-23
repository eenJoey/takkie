use std::sync::{Arc, Mutex};

use app::models::*;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::db::Json as JsonColumn;
use laravel::http::client::{self, Request};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::civil::Date;
use serde_json::{Value, json};
use web_push_native::p256::SecretKey;
use web_push_native::{Auth, decrypt};

use crate::{at, join, member};

fn settings(times: &[&str], endpoint: Option<&str>) -> Value {
    json!({
        "enabled": true,
        "times": times,
        "only_assigned": true,
        "timezone": "Europe/Amsterdam",
        "subscription": endpoint.map(|endpoint| json!({
            "endpoint": endpoint,
            "keys": { "p256dh": "BPublicKeyVoorbeeld", "auth": "AuthVoorbeeld" },
            "content_encoding": "aes128gcm",
        })),
    })
}

#[laravel::test]
async fn a_device_can_be_turned_on_and_off(app: Application) -> laravel::Result<()> {
    let (joey, _) = member("Joey").await;
    let endpoint = "https://fcm.googleapis.com/fcm/send/test";
    let save = |body: Value| app.post("/profiel/meldingen").json(&body).acting_as(&joey);
    save(settings(&["08:00", "18:00", "18:00"], Some(endpoint)))
        .await
        .assert_ok()
        .assert_json(json!({ "times": ["08:00", "18:00"] }));
    let stored = NotificationSetting::query().first().await?.unwrap();
    assert!(stored.enabled && stored.only_assigned);
    assert_eq!(stored.times.0, ["08:00", "18:00"]);
    assert_eq!(PushSubscription::of(joey.id).await?.len(), 1);

    save(settings(&["08:00"], Some("http://evil.example/x")))
        .await
        .assert_unprocessable();
    save(settings(&["later"], None))
        .await
        .assert_unprocessable()
        .assert_see("Vul een geldige tijd in (uu:mm)");
    save(settings(&["01:00"; 6], None)).await.assert_unprocessable();
    save(settings(&[], None)).await.assert_unprocessable();

    app.delete("/profiel/meldingen/apparaat")
        .json(json!({ "endpoint": endpoint }))
        .acting_as(&joey)
        .await
        .assert_ok();
    assert!(PushSubscription::of(joey.id).await?.is_empty());
    assert!(NotificationSetting::query().first().await?.unwrap().enabled);

    Ok(())
}

fn device_key() -> SecretKey {
    SecretKey::from_slice(&[2; 32]).unwrap()
}

/// Een aangemeld apparaat waarvan de test de sleutel kent, zodat we de melding kunnen ontcijferen.
async fn device(user: &User) {
    create!(PushSubscription {
        subscribable_type: PushSubscription::USER,
        subscribable_id: user.id,
        endpoint: format!("https://push.example.test/{}", user.id),
        public_key: Some(URL_SAFE_NO_PAD.encode(device_key().public_key().to_sec1_bytes())),
        auth_token: Some(URL_SAFE_NO_PAD.encode([3; 16])),
    })
    .await
    .unwrap();
}

async fn remind_at_eight(user: &User, only_assigned: bool) -> NotificationSetting {
    create!(NotificationSetting {
        user_id: user.id,
        enabled: true,
        times: JsonColumn(vec!["08:00".to_owned()]),
        timezone: "Europe/Amsterdam",
        only_assigned,
    })
    .await
    .unwrap()
}

async fn task(household: &Household, title: &str, due: &str, assigned_to: Option<u64>) {
    let list = household.tasks_list().await.unwrap();
    let due_date = Some(due.parse::<Date>().unwrap());
    create!(Task {
        household_id: household.id,
        list_id: list.id,
        title,
        due_date,
        assigned_to
    })
    .await
    .unwrap();
}

/// Vangt meldingen op zoals de browser ze zou ontcijferen.
fn push_service(status: u16) -> (client::HttpFake, Arc<Mutex<Vec<Value>>>) {
    let received = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::clone(&received);
    let fake = client::fake().with("push.example.test/*", move |request: &Request| {
        assert!(request.header("authorization").unwrap().starts_with("vapid "));
        let body = decrypt(
            request.body().to_vec(),
            &device_key(),
            &Auth::clone_from_slice(&[3; 16]),
        )
        .unwrap();
        store.lock().unwrap().push(serde_json::from_slice(&body).unwrap());
        status
    });

    (fake, received)
}

#[laravel::test]
async fn reminders_go_out_at_the_chosen_time(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2026-10-27 08:05"));
    let (joey, household) = member("Joey").await;
    device(&joey).await;
    let mut settings = remind_at_eight(&joey, false).await;
    let (_fake, received) = push_service(201);
    let count = || received.lock().unwrap().len();

    app.command("reminders:send").await.assert_successful();
    assert_eq!(count(), 0, "niets open");
    task(&household, "Morgen pas", "2026-10-28", None).await;
    task(&household, "Afwassen", "2026-10-27", None).await;
    app.command("reminders:send").await.assert_successful();
    task(&household, "Stofzuigen", "2026-10-20", None).await;
    app.command("reminders:send").await.assert_successful();
    {
        let received = received.lock().unwrap();
        assert_eq!(received[0]["title"], "Takkie — tijd voor taken ✓");
        assert_eq!(received[0]["body"], "Afwassen");
        assert_eq!(received[0]["data"], json!({ "url": "/dashboard" }));
        assert_eq!(received[1]["body"], "2 taken staan open, o.a. Stofzuigen");
    }

    app.travel_to(at("2026-10-27 09:00"));
    app.command("reminders:send").await.assert_successful();
    app.travel_to(at("2026-10-27 08:05"));
    update!(settings { enabled: false }).await?;
    app.command("reminders:send").await.assert_successful();
    assert_eq!(count(), 2);

    Ok(())
}

#[laravel::test]
async fn only_assigned_skips_tasks_of_others(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2026-10-27 08:05"));
    let (joey, household) = member("Joey").await;
    let sanne = join(&household, "Sanne").await;
    device(&joey).await;
    remind_at_eight(&joey, true).await;
    task(&household, "Voor Sanne", "2026-10-27", Some(sanne.id)).await;
    task(&household, "Voor iedereen", "2026-10-27", None).await;
    let (_fake, received) = push_service(201);
    app.command("reminders:send").await.assert_successful();
    assert_eq!(received.lock().unwrap()[0]["body"], "Voor iedereen");

    Ok(())
}

#[laravel::test]
async fn a_revoked_device_is_forgotten(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2026-10-27 08:05"));
    let (joey, household) = member("Joey").await;
    device(&joey).await;
    remind_at_eight(&joey, false).await;
    task(&household, "Afwassen", "2026-10-27", None).await;
    let (_fake, _) = push_service(410);
    app.command("reminders:send").await.assert_successful();
    assert!(PushSubscription::of(joey.id).await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn whoever_saved_a_copy_hears_about_changes(_app: Application) -> laravel::Result<()> {
    let (joey, household) = member("Joey").await;
    let (buur, foreign) = member("Buur").await;
    device(&joey).await;
    device(&buur).await;
    let source = create!(Recipe {
        household_id: foreign.id,
        title: "Lasagne",
        slug: "lasagne",
        visibility: RecipeVisibility::Public,
    })
    .await?;
    let copy = app::actions::copy_public_recipe(&joey, &source, household.id).await?;
    let (_fake, received) = push_service(201);
    assert_eq!(app::actions::notify_recipe_copies(&source, buur.id).await?, 1);
    let received = received.lock().unwrap();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0]["data"]["url"], format!("/recipes/{}", copy.slug));

    Ok(())
}

#[laravel::test]
async fn reminders_are_scheduled(app: Application) {
    app.command("schedule:list")
        .await
        .assert_successful()
        .assert_output_contains("reminders:send");
}
