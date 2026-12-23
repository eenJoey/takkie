use app::models::*;
use laravel::http::client::Attachment;
use laravel::model::update;
use laravel::storage;
use laravel::testing::prelude::*;

use crate::{join, member, toast};

#[laravel::test]
async fn name_start_page_and_colours_are_saved(app: Application) -> laravel::Result<()> {
    let (joey, _) = member("Joey").await;
    app.get("/profiel")
        .acting_as(&joey)
        .await
        .assert_see("joey@voorbeeld.nl")
        .assert_see("Held-level 6");
    let name = |name: String| {
        app.post("/profiel/naam")
            .from("/profiel")
            .form([("name", name)])
            .acting_as(&joey)
    };
    name("  Joey B  ".into())
        .await
        .assert_session_has("flash.toast", toast("success", "Naam opgeslagen"));
    name("   ".into())
        .follow_redirects()
        .await
        .assert_see("Vul een naam in");
    name("a".repeat(61))
        .follow_redirects()
        .await
        .assert_see("Naam mag maximaal 60 tekens zijn");

    app.post("/profiel/start")
        .form([("start_page", "recipes")])
        .acting_as(&joey)
        .await
        .assert_redirect();
    app.post("/profiel/kleuren")
        .form([("theme", "ocean-dark")])
        .acting_as(&joey)
        .await
        .assert_redirect();
    app.post("/profiel/kleuren")
        .from("/profiel")
        .form([("theme", "nep")])
        .acting_as(&joey)
        .await
        .assert_redirect_back_with_errors(&["theme"]);
    let joey = User::find_or_fail(joey.id).await?;
    assert_eq!((joey.name.as_str(), joey.theme), ("Joey B", Some(Theme::OceanDark)));
    app.get("/").acting_as(&joey).await.assert_redirect_to("/recipes");
    app.get("/recipes")
        .acting_as(&joey)
        .await
        .assert_see_html(r#"data-theme="ocean-dark""#);

    Ok(())
}

#[laravel::test]
async fn a_photo_replaces_the_old_one_and_is_private(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let (joey, household) = member("Joey").await;
    let upload = |photo: Attachment| {
        app.post("/profiel/foto")
            .from("/profiel")
            .attach("photo", photo)
            .acting_as(&joey)
    };
    upload(Attachment::fake_image("foto.png", 200, 200))
        .await
        .assert_session_has("flash.toast", toast("success", "Profielfoto bijgewerkt"));
    let first = User::find_or_fail(joey.id).await?.avatar.unwrap();
    assert!(
        first.starts_with(&format!("avatars/{}/avatar-", joey.id)) && first.ends_with(".png"),
        "{first}"
    );
    let joey = User::find_or_fail(joey.id).await?;
    let upload = |photo: Attachment| {
        app.post("/profiel/foto")
            .from("/profiel")
            .attach("photo", photo)
            .acting_as(&joey)
    };
    app.travel(1.minute());
    upload(Attachment::fake_image("nieuw.png", 100, 100))
        .await
        .assert_redirect();
    let second = User::find_or_fail(joey.id).await?.avatar.unwrap();
    assert_ne!(first, second);
    assert!(storage::exists(&second).await?, "nieuwe foto staat er");
    assert!(!storage::exists(&first).await?, "oude foto is weg");

    upload(Attachment::fake("cv.pdf", 10))
        .follow_redirects()
        .await
        .assert_see("Alleen JPG, PNG of WebP");
    let mut large = b"\xFF\xD8\xFF\xE0\x00\x10JFIF\x00".to_vec();
    large.resize(6_000 * 1024, 0);
    upload(Attachment::from_data(large, "groot.jpg"))
        .follow_redirects()
        .await
        .assert_see("Afbeelding mag maximaal 5 MB zijn");

    let url = format!("/avatars/{}", joey.id);
    let sanne = join(&household, "Sanne").await;
    let (buur, _) = member("Buur").await;
    for user in [&joey, &sanne] {
        app.get(&url)
            .acting_as(user)
            .await
            .assert_ok()
            .assert_header("cache-control", "private, max-age=86400");
    }
    app.get(&url).acting_as(&buur).await.assert_not_found();
    app.get(&url).await.assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn google_photos_are_used_directly_and_households_can_be_switched(app: Application) -> laravel::Result<()> {
    let (mut joey, first) = member("Joey").await;
    app::actions::create_household(&joey, "Tweede").await?;
    update!(joey {
        avatar: Some("https://lh3.googleusercontent.com/a/x".to_owned())
    })
    .await?;
    app.get("/profiel")
        .acting_as(&joey)
        .await
        .assert_see_html("https://lh3.googleusercontent.com/a/x");
    app.get(format!("/avatars/{}", joey.id))
        .acting_as(&joey)
        .await
        .assert_not_found();
    app.post("/household/switch")
        .form([("household_id", first.id.to_string()), ("from_profile", "1".to_owned())])
        .acting_as(&joey)
        .await
        .assert_redirect_to("/profiel")
        .assert_session_has("flash.toast", toast("success", "Gewisseld naar Huis van Joey"));

    Ok(())
}
