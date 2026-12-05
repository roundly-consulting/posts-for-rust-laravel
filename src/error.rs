//! The package's one error type, with the PHP twin's exception messages (PHP ships them in
//! English only, without language files).

use media_library_for_rust_laravel::MediaError;
use package_toolkit_for_rust_laravel::config::ConfigError;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use sluggable_for_rust_laravel::SluggableError;

use crate::enums::PostStatus;

/// Everything the posts API can fail with.
#[derive(Debug, Clone, thiserror::Error, laravel::errors::Status)]
#[non_exhaustive]
pub enum PostsError {
    /// `InvalidPostStatusTransitionException::between()`: an archived post may only go back to
    /// draft.
    #[error("Cannot transition a post from [{from}] to [{to}].")]
    #[status(422)]
    InvalidTransition {
        /// The stored status.
        from: PostStatus,
        /// The status asked for.
        to: PostStatus,
    },

    /// `InvalidPostStatusTransitionException::scheduledWithoutDate()`.
    #[error("A scheduled post needs a publish date.")]
    #[status(422)]
    ScheduledWithoutDate,

    /// `InvalidCategoryParentException::wouldCycle()`: the parent is the category itself or one
    /// of its descendants.
    #[error("Category [{parent}] cannot be the parent of category [{category}]: the hierarchy would loop.")]
    #[status(422)]
    CategoryCycle {
        /// The category's key (`?` before it is saved).
        category: String,
        /// The parent asked for.
        parent: String,
    },

    /// A host model reference whose key doesn't fit the author key type this build stores
    /// (`POSTS_KEY_TYPE`).
    #[error("The key of [{}#{}] doesn't fit the author key type [{}].", .0.kind, .0.id, crate::keys::author_key_type())]
    #[status(422)]
    UnsupportedKey(ModelRef),

    /// Sluggable refused a slug with a client status (a `4xx`). Its own [`SluggableError`] is
    /// inside: [`PostsError::slug`] reads it. A server-class sluggable error (a taken or locked
    /// slug, a database failure, …) is a [`PostsError::Framework`], answered `500` and reported,
    /// as the PHP twin lets it bubble up.
    #[error("{0}")]
    #[status(422)]
    Slug(laravel::Error),

    /// The media library refused with a client status (a `4xx`). Its own [`MediaError`] is inside:
    /// [`PostsError::media`] reads it. A server-class media error is a [`PostsError::Framework`].
    #[error("{0}")]
    #[status(422)]
    Media(laravel::Error),

    /// A setting the package can't run with (the PHP `InvalidConfigurationException`).
    #[error("{0}")]
    #[status(500)]
    InvalidConfiguration(ConfigError),

    /// A framework error: the database, a view or the container failed.
    #[error("{0}")]
    #[status(500)]
    Framework(laravel::Error),
}

impl From<laravel::Error> for PostsError {
    fn from(error: laravel::Error) -> Self {
        Self::lift(error)
    }
}

impl From<ConfigError> for PostsError {
    fn from(error: ConfigError) -> Self {
        Self::InvalidConfiguration(error)
    }
}

impl From<SluggableError> for PostsError {
    fn from(error: SluggableError) -> Self {
        Self::refusal(laravel::Error::from(error), Self::Slug)
    }
}

impl From<MediaError> for PostsError {
    fn from(error: MediaError) -> Self {
        match error {
            MediaError::Framework(inner) => Self::lift(inner),
            other => Self::refusal(laravel::Error::from(other), Self::Media),
        }
    }
}

impl From<likes_for_rust_laravel::LikesError> for PostsError {
    fn from(error: likes_for_rust_laravel::LikesError) -> Self {
        Self::lift(laravel::Error::from(error))
    }
}

impl From<reports_for_rust_laravel::ReportsError> for PostsError {
    fn from(error: reports_for_rust_laravel::ReportsError) -> Self {
        Self::lift(laravel::Error::from(error))
    }
}

impl PostsError {
    /// The package error inside a framework error (one that crossed a transaction, a hook or a
    /// listener), else the framework error itself.
    #[must_use]
    pub fn lift(error: laravel::Error) -> Self {
        if let Some(posts) = error.downcast_ref::<Self>() {
            return posts.clone();
        }
        if error.downcast_ref::<SluggableError>().is_some() {
            return Self::refusal(error, Self::Slug);
        }
        if error.downcast_ref::<MediaError>().is_some() {
            return Self::refusal(error, Self::Media);
        }
        Self::Framework(error)
    }

    /// A dependency's error as `wrap` (a `422`) when its own status is a client one, else as a
    /// framework error: a `4xx` is never reported, so a database failure must stay a `500`.
    fn refusal(error: laravel::Error, wrap: fn(laravel::Error) -> Self) -> Self {
        if error.status().is_server_error() {
            Self::Framework(error)
        } else {
            wrap(error)
        }
    }

    /// Sluggable's error, when it refused a slug.
    #[must_use]
    pub fn slug(&self) -> Option<&SluggableError> {
        match self {
            Self::Slug(error) | Self::Framework(error) => error.downcast_ref::<SluggableError>(),
            _ => None,
        }
    }

    /// The media library's error, when it refused or failed.
    #[must_use]
    pub fn media(&self) -> Option<&MediaError> {
        match self {
            Self::Media(error) | Self::Framework(error) => error.downcast_ref::<MediaError>(),
            _ => None,
        }
    }
}

/// `error` as a framework error, keeping the package error inside it.
pub(crate) fn framework(error: PostsError) -> laravel::Error {
    match error {
        PostsError::Framework(inner) => inner,
        other => laravel::Error::from(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_match_the_php_twin() {
        assert_eq!(
            PostsError::InvalidTransition {
                from: PostStatus::Archived,
                to: PostStatus::Published
            }
            .to_string(),
            "Cannot transition a post from [archived] to [published]."
        );
        assert_eq!(
            PostsError::CategoryCycle {
                category: "5".to_owned(),
                parent: "7".to_owned()
            }
            .to_string(),
            "Category [7] cannot be the parent of category [5]: the hierarchy would loop."
        );
    }

    #[test]
    fn package_errors_survive_the_framework() {
        let lifted = PostsError::lift(framework(PostsError::ScheduledWithoutDate));
        assert!(matches!(lifted, PostsError::ScheduledWithoutDate));
        let config = PostsError::from(ConfigError::missing("x"));
        assert!(matches!(
            PostsError::lift(framework(config)),
            PostsError::InvalidConfiguration(_)
        ));
        assert!(PostsError::ScheduledWithoutDate.media().is_none());
    }
}
