//! The README's usage example, run as written.

mod common;

use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use posts_for_rust_laravel::{HasPosts, PostStatus, posts};

#[laravel::test(app = common::create)]
async fn the_readme_example_works(app: Application) -> laravel::Result<()> {
    app.travel_to(
        "2026-09-28T12:00:00Z"
            .parse::<Timestamp>()
            .map_err(|error| laravel::Error::msg(error.to_string()))?,
    );
    let user = common::author("Ada").await?;
    let next_monday: Timestamp = "2026-10-05T08:00:00Z"
        .parse()
        .map_err(|_| laravel::Error::msg("date"))?;

    let post = posts()
        .await?
        .draft()
        .title("en", "Hello World")
        .title("sk", "Ahoj svet")
        .content("en", "<p>Our first post.</p>")
        .by(ModelRef::of(&user))
        .tags(["rust", "laravel"])
        .schedule(next_monday)
        .await?; // the posts:publish-scheduled command publishes it

    let found = posts().await?.find_by_slug("ahoj-svet", None).await?; // a slug in any locale
    let live = posts().await?.published().get().await?; // live posts only, never trashed ones
    let meta = post.render_meta_tags().await?; // <title>, Open Graph and Twitter tags

    assert_eq!(post.status, PostStatus::Scheduled);
    assert_eq!(found.map(|found| found.id), Some(post.id));
    assert_eq!(live.len(), 0);
    assert!(meta.contains("<title>Hello World</title>"), "{meta}");
    assert_eq!(post.live_tags().await?.len(), 2);
    assert_eq!(user.posts().await?.count().await?, 1);

    app.travel_to(next_monday);
    app.command("posts:publish-scheduled").await.assert_successful();
    assert_eq!(posts().await?.published().count().await?, 1);
    Ok(())
}
