//! Categories (a tree guarded against loops, trashed rows included) and tags, the scopes that
//! filter by them, and the explicit published / soft-delete visibility.

mod common;

use laravel::model::update;
use laravel::testing::prelude::*;
use posts_for_rust_laravel::{Category, Post, PostStatus, PostsError, Tag, posts};

async fn attach(post: &Post, category: &Category) -> laravel::Result<()> {
    post.categories().attach(category.id).await?;
    Ok(())
}

#[laravel::test(app = common::create)]
async fn categories_form_a_tree(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let root = Category::factory().create().await?;
    let child = Category::factory().child_of(&root).create().await?;
    let grandchild = Category::factory().child_of(&child).create().await?;
    assert_eq!(grandchild.parent().await?.map(|parent| parent.id), Some(child.id));
    assert!(root.parent().await?.is_none());
    assert_eq!(root.children().await?.len(), 1);
    let ancestors: Vec<i64> = grandchild
        .ancestors()
        .await?
        .iter()
        .map(|category| category.id)
        .collect();
    assert_eq!(ancestors, [child.id, root.id]);
    let descendants: Vec<i64> = root.descendants().await?.iter().map(|category| category.id).collect();
    assert_eq!(descendants, [child.id, grandchild.id]);
    assert_ne!(root.translated_name(), "");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_category_never_becomes_its_own_ancestor(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let root = Category::factory().create().await?;
    let child = Category::factory().child_of(&root).create().await?;
    let mut grandchild = Category::factory().child_of(&child).create().await?;
    let mut looped = root.clone();
    let error = update!(looped {
        parent_id: Some(grandchild.id)
    })
    .await
    .expect_err("a loop");
    let error = PostsError::lift(error);
    assert!(matches!(error, PostsError::CategoryCycle { .. }), "{error:?}");
    assert_eq!(
        error.to_string(),
        format!(
            "Category [{}] cannot be the parent of category [{}]: the hierarchy would loop.",
            grandchild.id, root.id
        )
    );
    let mut itself = root.clone();
    assert!(
        update!(itself {
            parent_id: Some(root.id)
        })
        .await
        .is_err()
    );

    // A trashed descendant still counts: restoring it would close the loop.
    update!(grandchild {
        deleted_at: Some(laravel::time::Timestamp::now())
    })
    .await?;
    let mut again = root.clone();
    assert!(
        update!(again {
            parent_id: Some(grandchild.id)
        })
        .await
        .is_err()
    );

    // Moving to an unrelated parent is fine.
    let other = Category::factory().create().await?;
    let mut moved = child.clone();
    update!(moved {
        parent_id: Some(other.id)
    })
    .await?;
    assert_eq!(moved.parent().await?.map(|parent| parent.id), Some(other.id));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_scopes_filter_explicitly(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = posts().await?;
    let news = Category::factory().create().await?;
    let live = Post::factory().published().create().await?;
    let draft = Post::factory().draft().create().await?;
    Post::factory().scheduled().create().await?;
    Post::factory().archived().create().await?;
    let mut trashed = Post::factory().published().create().await?;
    trashed.trash().await?;
    attach(&live, &news).await?;
    attach(&draft, &news).await?;

    // Visibility is explicit: `query()` keeps trashed rows out, `Post::query()` doesn't.
    assert_eq!(Post::query().count().await?, 5);
    assert_eq!(api.query().count().await?, 4);
    assert_eq!(api.published().count().await?, 1);
    assert_eq!(Post::query().filter(Post::only_trashed()).count().await?, 1);
    for (scope, count) in [
        (Post::published(), 1),
        (Post::drafts(), 1),
        (Post::scheduled(), 1),
        (Post::archived(), 1),
    ] {
        assert_eq!(api.query().filter(scope).count().await?, count);
    }
    assert_eq!(api.published().filter(Post::in_category(&news)).count().await?, 1);
    assert_eq!(api.query().filter(Post::in_category(&news)).count().await?, 2);
    let slug = posts_for_rust_laravel::Translatable::translate(&news, "slug");
    assert_eq!(
        api.query().filter(Post::in_category_slug(&slug).await?).count().await?,
        2
    );
    assert_eq!(
        api.query()
            .filter(Post::in_category_slug("none").await?)
            .count()
            .await?,
        0
    );
    assert_eq!(news.live_posts().await?.len(), 2);
    assert_eq!(live.live_categories().await?.len(), 1);

    live.sync_tags(vec!["rust".into()]).await?;
    let rust = Tag::query()
        .filter(Tag::named("rust", "en"))
        .first()
        .await?
        .ok_or_else(|| laravel::Error::msg("tag"))?;
    assert_eq!(api.query().filter(Post::with_tag(&rust)).count().await?, 1);
    assert_eq!(api.query().filter(Post::with_tag_slug("rust").await?).count().await?, 1);
    assert_eq!(api.query().filter(Post::with_tag_slug("php").await?).count().await?, 0);
    assert_eq!(Tag::query().filter(Tag::kept()).count().await?, 1);
    assert_eq!(Tag::query().filter(Tag::only_trashed()).count().await?, 0);
    assert_eq!(Category::query().filter(Category::kept()).count().await?, 1);
    assert_eq!(Category::query().filter(Category::only_trashed()).count().await?, 0);
    assert_eq!(live.status, PostStatus::Published);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_post_is_found_by_its_slug(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = posts().await?;
    let post = api.draft().title("en", "Hello").title("sk", "Ahoj").save().await?;
    assert_eq!(
        api.find_by_slug("hello", None).await?.map(|found| found.id),
        Some(post.id)
    );
    assert_eq!(
        api.find_by_slug("ahoj", Some("sk")).await?.map(|found| found.id),
        Some(post.id)
    );
    assert!(api.find_by_slug("ahoj", Some("en")).await?.is_none());
    assert_eq!(
        api.find_by_slug("ahoj", None).await?.map(|found| found.id),
        Some(post.id),
        "any locale"
    );
    assert!(api.find_by_slug("missing", None).await?.is_none());
    let twin = api.draft().title("en", "Hello").save().await?;
    assert_eq!(
        posts_for_rust_laravel::Translatable::translate(&twin, "slug"),
        "hello-2",
        "slugs stay unique, as PHP numbers them"
    );
    let mut trashed = post.clone();
    trashed.trash().await?;
    assert!(api.find_by_slug("hello", None).await?.is_none());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn children_come_by_position_then_key(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let root = Category::factory().create().await?;
    let mut second = Category::factory().child_of(&root).create().await?;
    update!(second { position: 2 }).await?;
    let mut first = Category::factory().child_of(&root).create().await?;
    update!(first { position: 1 }).await?;
    let ids: Vec<_> = root.children().await?.into_iter().map(|child| child.id).collect();
    assert_eq!(ids, [first.id, second.id]);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn categories_and_tags_trash_and_restore(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let mut category = Category::factory().create().await?;
    let mut tag = Tag::factory().create().await?;
    category.trash().await?;
    tag.trash().await?;
    assert!(category.deleted_at.is_some() && tag.deleted_at.is_some());
    assert_eq!(Category::query().filter(Category::kept()).count().await?, 0);
    assert_eq!(Tag::query().filter(Tag::kept()).count().await?, 0);
    category.restore().await?;
    tag.restore().await?;
    assert_eq!(Category::query().filter(Category::kept()).count().await?, 1);
    assert_eq!(Tag::query().filter(Tag::kept()).count().await?, 1);
    Ok(())
}
