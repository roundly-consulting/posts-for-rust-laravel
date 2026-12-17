//! The two key axes (the PHP twin's `posts.primary_key_type` and `posts.key_type`): the posts
//! tables' own ids and the author models' ids, each chosen at build time because a model's field
//! types can't follow runtime config.

use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

use crate::error::PostsError;

#[cfg(all(feature = "ulid-ids", feature = "uuid-ids"))]
compile_error!("enable one of the `ulid-ids` and `uuid-ids` features, not both");

#[cfg(all(feature = "ulid-keys", feature = "uuid-keys"))]
compile_error!("enable one of the `ulid-keys` and `uuid-keys` features, not both");

/// The key of a post, category or tag: an auto-incrementing integer, or a ULID / version 7 UUID
/// with the `ulid-ids` / `uuid-ids` feature (`POSTS_PRIMARY_KEY_TYPE`).
#[cfg(not(any(feature = "ulid-ids", feature = "uuid-ids")))]
pub type PostId = i64;
/// The key of a post, category or tag (the `ulid-ids` feature): the framework's `Ulid`, bound and
/// stored lower case as PHP's `HasUlids` writes it.
#[cfg(feature = "ulid-ids")]
pub type PostId = laravel::str::Ulid;
/// The key of a post, category or tag (the `uuid-ids` feature).
#[cfg(feature = "uuid-ids")]
pub type PostId = laravel::str::Uuid;

/// The key of an author model: an integer, or a ULID / UUID with the `ulid-keys` / `uuid-keys`
/// feature (`POSTS_KEY_TYPE`).
#[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
pub type AuthorId = i64;
/// The key of an author model (the `ulid-keys` feature): the framework's `Ulid`, bound and stored
/// lower case.
#[cfg(feature = "ulid-keys")]
pub type AuthorId = laravel::str::Ulid;
/// The key of an author model (the `uuid-keys` feature).
#[cfg(feature = "uuid-keys")]
pub type AuthorId = laravel::str::Uuid;

/// The key of a row not stored yet: `0`, the nil UUID or the all-zero ULID (`Ulid` has no
/// `Default`). [`Post::exists`](crate::Post::exists) compares against it.
#[cfg(not(feature = "ulid-ids"))]
pub(crate) fn unsaved_id() -> PostId {
    PostId::default()
}

/// The key of a row not stored yet: the all-zero ULID (`Ulid` has no `Default`).
#[cfg(feature = "ulid-ids")]
pub(crate) fn unsaved_id() -> PostId {
    package_toolkit_for_rust_laravel::ulid::nil()
}

/// The id type this build stores for the posts tables (`bigint`, `ulid` or `uuid`).
pub const fn primary_key_type() -> &'static str {
    if cfg!(feature = "ulid-ids") {
        "ulid"
    } else if cfg!(feature = "uuid-ids") {
        "uuid"
    } else {
        "bigint"
    }
}

/// The author key type this build stores (`bigint`, `ulid` or `uuid`).
pub const fn author_key_type() -> &'static str {
    if cfg!(feature = "ulid-keys") {
        "ulid"
    } else if cfg!(feature = "uuid-keys") {
        "uuid"
    } else {
        "bigint"
    }
}

/// `key` as a key of `T`. On a bigint build only the canonical integer spelling counts
/// ([`RefKey::as_int`]): `"5"` and `5`, never `"05"`, `"+5"`, `" 5"` or `"-5"`, so one row never
/// answers to many keys. A ULID reads all lower or all upper case, never mixed.
fn parse<T: std::str::FromStr>(key: &RefKey, kind: &str) -> Option<T> {
    match kind {
        "bigint" => key.as_int().filter(|id| *id >= 0)?.to_string().parse().ok(),
        "ulid" => {
            // `Ulid`'s own parser reads mixed case too.
            let text = key.to_string();
            package_toolkit_for_rust_laravel::ulid::parse_one_case(&text)?;
            text.parse().ok()
        }
        _ => key.to_string().parse().ok(),
    }
}

/// The author's stored key, or [`PostsError::UnsupportedKey`] when it doesn't fit this build's
/// author key type.
///
/// # Errors
///
/// [`PostsError::UnsupportedKey`].
pub fn author_id(author: &ModelRef) -> Result<AuthorId, PostsError> {
    parse(&author.id, author_key_type()).ok_or_else(|| PostsError::UnsupportedKey(author.clone()))
}

/// A post, category or tag key from its text (a route segment, a reference), when it fits this
/// build's key type: a canonical integer on bigint builds (`"007"` is refused).
pub fn post_id(key: &str) -> Option<PostId> {
    parse(&RefKey::String(key.to_owned()), primary_key_type())
}

/// The text of a key, as references and events carry it.
// By reference: the key is a `Copy` integer only under the default features.
#[allow(clippy::trivially_copy_pass_by_ref)]
pub fn text(id: &PostId) -> String {
    id.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    #[test]
    fn author_keys_are_canonical() {
        assert_eq!(author_id(&ModelRef::new("user", "5")).ok(), Some(5));
        assert_eq!(author_id(&ModelRef::new("user", 7)).ok(), Some(7));
        // A non-canonical spelling would let one author answer to many keys: refused.
        for alias in ["05", "+5", " 5", "5 ", "-5"] {
            assert!(author_id(&ModelRef::new("user", alias)).is_err(), "{alias}");
        }
        assert!(author_id(&ModelRef::new("user", -5)).is_err());
        assert!(author_id(&ModelRef::new("user", "abc")).is_err());
        assert_eq!(author_key_type(), "bigint");
    }

    #[cfg(not(any(feature = "ulid-ids", feature = "uuid-ids")))]
    #[test]
    fn post_keys_are_canonical() {
        assert_eq!(post_id("7"), Some(7));
        assert_eq!(post_id("0"), Some(0));
        for alias in ["007", "+7", " 7", "7 ", "-7", "x", ""] {
            assert_eq!(post_id(alias), None, "{alias}");
        }
        assert_eq!(text(&3), "3");
        assert_eq!(primary_key_type(), "bigint");
    }

    // One row never answers to many spellings: a ULID reads all lower or all upper case, never
    // mixed (laravel-rust 0.4's `Ulid` parser would read it).
    #[cfg(feature = "ulid-ids")]
    #[test]
    fn ulid_post_keys_read_one_case_only() {
        let lower = "01arz3ndektsv4rrffq69g5fav";
        let id = post_id(lower).map(|id| text(&id));
        assert_eq!(id.as_deref(), Some(lower));
        assert_eq!(
            post_id(&lower.to_ascii_uppercase()).map(|id| text(&id)).as_deref(),
            Some(lower)
        );
        assert_eq!(post_id("01arz3ndektsv4rrffq69g5faV"), None);
        assert_eq!(post_id("01ARZ3NDEKTSV4RRFFQ69G5FAv"), None);
    }

    #[cfg(feature = "ulid-keys")]
    #[test]
    fn ulid_author_keys_read_one_case_only() {
        let lower = "01arz3ndektsv4rrffq69g5fav";
        assert_eq!(
            author_id(&ModelRef::new("user", lower))
                .map(|id| id.to_string())
                .ok()
                .as_deref(),
            Some(lower)
        );
        assert!(author_id(&ModelRef::new("user", lower.to_ascii_uppercase())).is_ok());
        assert!(author_id(&ModelRef::new("user", "01arz3ndektsv4rrffq69g5faV")).is_err());
        assert!(author_id(&ModelRef::new("user", 5)).is_err());
    }
}
