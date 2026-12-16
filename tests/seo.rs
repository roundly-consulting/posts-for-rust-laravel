//! The meta tags and JSON-LD: settings, overrides, the author name, and no class names.

mod common;

use laravel::testing::prelude::*;
use posts_for_rust_laravel::data::SeoData;
use posts_for_rust_laravel::{PostsConfig, posts};
use testing_for_rust_laravel::json::assert_no_class_names;

async fn with<T>(change: impl FnOnce(&mut PostsConfig), work: impl Future<Output = T>) -> T {
    let mut settings = PostsConfig::current();
    change(&mut settings);
    settings.scope(work).await
}

fn create_branded() -> Application {
    common::create_with(&[
        ("POSTS_SITE_NAME", "Roundly"),
        ("POSTS_TWITTER_SITE", "@roundly"),
        ("POSTS_PUBLISHER_NAME", "Roundly s.r.o."),
        ("POSTS_PUBLISHER_LOGO", "https://example.com/logo.png"),
    ])
}

#[laravel::test(app = create_branded)]
async fn the_meta_tags_and_json_ld_follow_the_settings(app: Application) -> laravel::Result<()> {
    app.travel_to(
        "2026-09-28T12:00:00Z"
            .parse::<laravel::time::Timestamp>()
            .map_err(|error| laravel::Error::msg(error.to_string()))?,
    );
    let author = common::author("Jane <Doe>").await?;
    let post = posts()
        .await?
        .draft()
        .title("en", "Hello & bye")
        .meta_description("en", "About </script>")
        .by(common::r(&author))
        .publish(None)
        .await?;
    let seo = post.seo_data().await?;
    assert_eq!(seo.og_site_name.as_deref(), Some("Roundly"));
    assert_eq!(seo.twitter_site.as_deref(), Some("@roundly"));
    let meta = post.render_meta_tags().await?;
    assert!(meta.contains("Hello &amp; bye"), "{meta}");
    assert!(meta.contains("@roundly"), "{meta}");
    let json_ld = post.to_json_ld().await?;
    let value = serde_json::Value::Object(json_ld.clone());
    assert_no_class_names(&value);
    assert_eq!(value["author"]["name"], "Jane <Doe>");
    assert_eq!(value["publisher"]["name"], "Roundly s.r.o.");
    assert_eq!(value["datePublished"], "2026-09-28T12:00:00+00:00");
    let script = post.render_json_ld().await?;
    assert!(script.starts_with("<script type=\"application/ld+json\">"), "{script}");
    assert!(
        !script.contains("</script>\"") && script.contains("\\u003C/script\\u003E"),
        "{script}"
    );

    let overridden = posts()
        .await?
        .seo(
            &post,
            SeoData {
                og_type: Some("website".to_owned()),
                robots: Some("noindex".to_owned()),
                ..SeoData::default()
            },
        )
        .await?;
    let meta = overridden.render_meta_tags().await?;
    assert!(meta.contains("noindex") && meta.contains("website"), "{meta}");
    let typed = with(
        |settings| settings.json_ld_type = "Article".to_owned(),
        overridden.to_json_ld(),
    )
    .await?;
    assert_eq!(typed["@type"], "Article");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_trashed_author_is_left_out_like_phps_morph_to(_app: Application) -> laravel::Result<()> {
    let mut author = common::author("Jane").await?;
    let post = posts()
        .await?
        .draft()
        .title("en", "Orphaned")
        .by(common::r(&author))
        .save()
        .await?;
    assert_eq!(post.to_json_ld().await?["author"]["name"], "Jane");
    // PHP's `morphTo` hides a soft-deleted author, so the JSON-LD names none.
    laravel::model::update!(author {
        deleted_at: Some(laravel::time::Timestamp::now())
    })
    .await?;
    let json_ld = serde_json::Value::Object(post.to_json_ld().await?);
    assert!(json_ld.get("author").is_none(), "{json_ld}");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_bare_post_has_lean_output(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let post = posts().await?.draft().title("en", "Bare").save().await?;
    let json_ld = serde_json::Value::Object(post.to_json_ld().await?);
    assert_no_class_names(&json_ld);
    assert!(
        json_ld.get("author").is_none() && json_ld.get("publisher").is_none(),
        "{json_ld}"
    );
    assert!(json_ld.get("datePublished").is_none(), "{json_ld}");
    let meta = post.render_meta_tags().await?;
    assert!(!meta.contains("twitter:site"), "{meta}");
    Ok(())
}
