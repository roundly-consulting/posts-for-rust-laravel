//! The `posts:*` commands.

use laravel::console::{Console, command};

/// Publish scheduled posts whose publish time has arrived.
#[command("posts:publish-scheduled")]
pub async fn publish_scheduled(console: &mut Console) -> laravel::Result<u8> {
    let count = crate::posts()
        .await?
        .publish_due()
        .await
        .map_err(laravel::Error::from)?;
    // stdout, as PHP's `info()` writes it.
    console.line(format!("Published {count} scheduled post(s)."));
    Ok(0)
}
