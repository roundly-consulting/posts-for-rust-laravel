//! A post is likeable (the likes crate) and reportable (the reports crate), as the PHP `Post`
//! implements `Likeable` and `Reportable` (`HasPostReactions`, `HasPostReports`).

use likes_for_rust_laravel::{HasLikes, LikeResource};
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::error::PostsError;
use crate::models::Post;

impl HasLikes for Post {}

// The reports crate keys subjects as integers (PHP's bigint morph columns refuse uuid/ulid keys
// on strict engines), so posts with uuid/ulid keys can't be reported.
#[cfg(not(any(feature = "ulid-ids", feature = "uuid-ids")))]
impl reports_for_rust_laravel::HasReports for Post {}

impl Post {
    /// The like payload for an API response (the PHP `likeState()`): the total count, the
    /// viewer's state and the per-reaction breakdown. Pass the viewer explicitly; `None` renders
    /// a guest.
    ///
    /// # Errors
    ///
    /// A likes or database error.
    pub async fn like_state(&self, viewer: Option<ModelRef>) -> Result<LikeResource, PostsError> {
        Ok(self.to_like_array(viewer).await?)
    }
}
