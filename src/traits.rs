//! The host-model trait (the PHP `HasPosts`).

use laravel::db::Builder;
use laravel::model::Model;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

use crate::error::PostsError;
use crate::models::Post;

/// Post authorship for a host model (typically the user), whatever its key type. The methods go
/// through the API, so a fake sees them.
pub trait HasPosts: Model<Key: Into<RefKey>> {
    /// The live posts this model wrote.
    ///
    /// # Errors
    ///
    /// [`PostsError::UnsupportedKey`] for a key that doesn't fit the author key type, or a
    /// container error.
    fn posts(&self) -> impl std::future::Future<Output = Result<Builder<Post>, PostsError>> + Send {
        let me = ModelRef::of(self);
        async move { crate::posts().await?.by(&me) }
    }
}
