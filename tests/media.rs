//! The featured image, the gallery, inline `[media:UUID]` rendering, the `og:image` fallback and
//! the variant warm-up on publish.

mod common;

use std::io::Cursor;

use laravel::queue;
use laravel::storage;
use laravel::testing::prelude::*;
use media_library_for_rust_laravel::data::AddMedia;
use media_library_for_rust_laravel::jobs::GenerateVariantsJob;
use media_library_for_rust_laravel::{HasMedia, Media};
use posts_for_rust_laravel::{IMAGE_MIME_TYPES, Post, PostsConfig, posts};

fn png(width: u32, height: u32) -> Vec<u8> {
    let image = image::RgbImage::from_fn(width, height, |x, _| {
        image::Rgb([u8::try_from(x % 255).unwrap_or(0), 9, 9])
    });
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .expect("encodes");
    bytes
}

async fn add(post: &Post, bucket: &str, bytes: Vec<u8>, name: &str) -> laravel::Result<Media> {
    Ok(post
        .media()
        .add(AddMedia::from_bytes(bytes, name).to_bucket(bucket))
        .await?)
}

async fn with<T>(change: impl FnOnce(&mut PostsConfig), work: impl Future<Output = T>) -> T {
    let mut settings = PostsConfig::current();
    change(&mut settings);
    settings.scope(work).await
}

async fn post_with(content: &str) -> laravel::Result<Post> {
    Ok(posts()
        .await?
        .draft()
        .title("en", "Media")
        .content("en", content)
        .save()
        .await?)
}

fn create_unladdered() -> Application {
    common::create_with(&[("POSTS_MEDIA_RESPONSIVE_WIDTHS", "none")])
}

#[laravel::test(app = create_unladdered)]
async fn the_featured_image_and_the_gallery(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    let post = post_with("").await?;
    assert!(post.featured_image().await?.is_none());
    assert_eq!(post.featured_image_url("").await?, "");
    let fallback = with(
        |settings| settings.media_featured_fallback_url = "https://example.com/none.png".to_owned(),
        post.featured_image_url(""),
    )
    .await?;
    assert_eq!(fallback, "https://example.com/none.png");

    add(&post, &Post::featured_bucket(), png(8, 8), "first.png").await?;
    let cover = add(&post, &Post::featured_bucket(), png(9, 9), "cover.png").await?;
    assert_eq!(
        post.featured_image().await?.map(|media| media.id),
        Some(cover.id),
        "a single file"
    );
    let url = post.featured_image_url("").await?;
    assert!(url.contains("cover.png"), "{url}");
    assert_eq!(
        post.featured_image_url("never-made").await?,
        url,
        "an unknown variant reads the original"
    );

    add(&post, &Post::gallery_bucket(), png(8, 8), "one.png").await?;
    add(&post, &Post::gallery_bucket(), png(10, 10), "two.png").await?;
    assert_eq!(post.gallery_images().await?.len(), 2);
    let urls = post.gallery_image_urls("thumb").await?;
    assert!(urls[0].contains("one.png") && urls[1].contains("two.png"), "{urls:?}");
    assert!(
        add(&post, &Post::gallery_bucket(), b"text".to_vec(), "notes.txt")
            .await
            .is_err(),
        "the gallery takes {IMAGE_MIME_TYPES:?} only"
    );

    // The og:image falls back to the featured image, unless switched off.
    let seo = post.seo_data().await?;
    assert_eq!(seo.og_image.as_deref(), Some(url.as_str()));
    let off = with(|settings| settings.media_seo_og_image = false, post.seo_data()).await?;
    assert!(off.og_image.is_none());
    Ok(())
}

#[laravel::test(app = create_unladdered)]
async fn inline_tokens_render_from_the_posts_own_content_bucket(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    let post = post_with("").await?;
    let photo = add(&post, &Post::content_bucket(), png(8, 8), "photo.png").await?;
    let notes = add(&post, &Post::content_bucket(), b"plain <notes>".to_vec(), "notes.txt").await?;
    let other = post_with("").await?;
    let foreign = add(&other, &Post::content_bucket(), png(11, 11), "foreign.png").await?;
    let body = format!(
        "<p>[media:{}] [media:{}|thumb] [media:{}] [media:{}] [media:x]</p>",
        photo.uuid, photo.uuid, notes.uuid, foreign.uuid
    );
    let mut post = post;
    laravel::model::update!(post {
        content: Some(posts_for_rust_laravel::locale_map([
            ("en", body.as_str()),
            ("sk", "<p>sk</p>")
        ]))
    })
    .await?;
    let html = post.render_content(None).await?;
    assert!(html.starts_with("<p><img src=\""), "{html}");
    assert!(html.contains("alt=\"photo\""), "{html}");
    assert!(html.contains(">notes</a>"), "{html}");
    assert!(html.ends_with("  [media:x]</p>"), "a foreign uuid is stripped: {html}");
    let kept = with(
        |settings| settings.media_inline_on_missing = "keep".to_owned(),
        post.render_content(None),
    )
    .await?;
    assert!(kept.contains(&format!("[media:{}]", foreign.uuid)), "{kept}");
    let raw = with(
        |settings| settings.media_inline_enabled = false,
        post.render_content(None),
    )
    .await?;
    assert_eq!(raw, body);
    assert_eq!(post.render_content(Some("sk")).await?, "<p>sk</p>");
    let defaulted = with(
        |settings| settings.media_inline_default_variant = "missing".to_owned(),
        post.render_content(None),
    )
    .await?;
    assert!(defaulted.contains("photo.png"), "{defaulted}");
    Ok(())
}

fn create_laddered() -> Application {
    common::create_with(&[("POSTS_MEDIA_RESPONSIVE_WIDTHS", "4")])
}

#[laravel::test(app = create_laddered)]
async fn a_generated_variant_is_used(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    let post = post_with("").await?;
    let photo = add(&post, &Post::content_bucket(), png(8, 8), "photo.png").await?;
    assert!(
        photo.has_generated_variant("responsive-4"),
        "{:?}",
        photo.generated_variants
    );
    let body = format!("[media:{}|responsive-4]", photo.uuid);
    let mut stored = post.clone();
    laravel::model::update!(stored {
        content: Some(posts_for_rust_laravel::locale_map([("en", body.as_str())]))
    })
    .await?;
    let html = stored.render_content(None).await?;
    assert!(html.contains("responsive-4"), "{html}");
    let featured = add(&stored, &Post::featured_bucket(), png(12, 12), "cover.png").await?;
    assert!(featured.has_generated_variant("responsive-4"));
    let og = with(
        |settings| settings.media_og_variant = "responsive-4".to_owned(),
        stored.seo_data(),
    )
    .await?;
    assert!(og.og_image.unwrap_or_default().contains("responsive-4"));
    Ok(())
}

#[laravel::test(app = create_laddered)]
async fn publishing_warms_the_media_variants(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    let post = post_with("").await?;
    let photo = add(&post, &Post::gallery_bucket(), png(8, 8), "photo.png").await?;
    // The warm-up job runs on the sync queue; the variant jobs it queues are recorded.
    let queue = queue::fake().only::<GenerateVariantsJob>();
    post.publish(None).await?;
    queue.assert_pushed_where::<GenerateVariantsJob>(|job| {
        job.media_id == photo.id && job.variant_names == ["responsive-4"]
    });
    Ok(())
}

#[laravel::test(app = create_laddered)]
async fn warming_can_be_switched_off(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    let post = post_with("").await?;
    add(&post, &Post::gallery_bucket(), png(8, 8), "photo.png").await?;
    let bare = post_with("").await?;
    let queue = queue::fake().only::<GenerateVariantsJob>();
    with(|settings| settings.media_warm_on_publish = false, post.publish(None)).await?;
    bare.publish(None).await?;
    queue.assert_not_pushed::<GenerateVariantsJob>();
    Ok(())
}

#[laravel::test(app = create_unladdered)]
async fn no_ladder_warms_nothing(app: Application) -> laravel::Result<()> {
    let _ = &app;
    storage::fake("public")?;
    let post = post_with("").await?;
    add(&post, &Post::gallery_bucket(), png(8, 8), "photo.png").await?;
    let queue = queue::fake().only::<GenerateVariantsJob>();
    post.publish(None).await?;
    queue.assert_not_pushed::<GenerateVariantsJob>();
    Ok(())
}
