//! The package's listeners: the reports bridge (the PHP `SyncPostVisibilityFromReports`) and the
//! media warm-up on publish (the PHP queued `WarmPostMediaVariants`).

use laravel::event::Event;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use reports_for_rust_laravel::events::{ReportResolved, ReportThresholdReached};

use crate::config::{OnResolved, PostsConfig};
use crate::enums::PostStatus;
use crate::error::PostsError;
use crate::events::PostPublished;
use crate::jobs::WarmPostMediaVariants;
use crate::keys;
use crate::models::Post;

/// Takes a live post whose report was upheld off the site (`POSTS_MODERATION_ON_RESOLVED`).
pub(crate) async fn report_resolved(event: Event<ReportResolved>) -> laravel::Result<()> {
    let Some(action) = PostsConfig::current().on_resolved().map_err(PostsError::from)? else {
        return Ok(());
    };
    unpublish(event.report.reported(), action).await
}

/// Archives a live post that crossed the reports threshold (`POSTS_MODERATION_AUTO_UNPUBLISH`).
pub(crate) async fn threshold_reached(event: Event<ReportThresholdReached>) -> laravel::Result<()> {
    if !PostsConfig::current().moderation_auto_unpublish {
        return Ok(());
    }
    unpublish(Some(event.subject.clone()), OnResolved::Archive).await
}

/// Acts on a post that is live or on its way there (published, or scheduled, which would go live
/// through `publish_due()`), through the API so a fake records it; drafts, archived and trashed
/// posts and other models are left alone.
async fn unpublish(subject: Option<ModelRef>, action: OnResolved) -> laravel::Result<()> {
    let Some(subject) = subject else {
        return Ok(());
    };
    if subject.kind != <Post as laravel::model::Model>::META.morph {
        return Ok(());
    }
    let Some(id) = keys::post_id(&subject.id.to_string()) else {
        return Ok(());
    };
    // The check and the move share one transaction under the row lock: a moderator who archives
    // the post meanwhile is seen, so a `Draft` action never revives an archived post.
    crate::actions::transaction(async move || {
        let Some(post) = Post::query()
            .filter(Post::id.eq(id) & Post::kept())
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(());
        };
        if !matches!(post.status, PostStatus::Published | PostStatus::Scheduled) {
            return Ok(());
        }
        match action {
            OnResolved::Draft => post.unpublish().await?,
            OnResolved::Archive => post.archive().await?,
        };
        Ok(())
    })
    .await?;
    Ok(())
}

/// Queues the media warm-up of a published post; the job carries the key only. The post is live
/// by now, so a failed push is reported, never returned: a caller would retry a publish that
/// already happened (and a create would insert the post twice).
pub(crate) async fn post_published(event: Event<PostPublished>) -> laravel::Result<()> {
    if let Err(error) = (WarmPostMediaVariants { post_id: event.post_id }).dispatch().await {
        laravel::report(error);
    }
    Ok(())
}
