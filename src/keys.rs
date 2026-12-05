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
/// The key of a post, category or tag (the `ulid-ids` feature).
#[cfg(feature = "ulid-ids")]
pub type PostId = laravel::str::Ulid;
/// The key of a post, category or tag (the `uuid-ids` feature).
#[cfg(feature = "uuid-ids")]
pub type PostId = laravel::str::Uuid;

/// The key of an author model: an integer, or a ULID / UUID with the `ulid-keys` / `uuid-keys`
/// feature (`POSTS_KEY_TYPE`).
#[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
pub type AuthorId = i64;
/// The key of an author model (the `ulid-keys` feature).
#[cfg(feature = "ulid-keys")]
pub type AuthorId = laravel::str::Ulid;
/// The key of an author model (the `uuid-keys` feature).
#[cfg(feature = "uuid-keys")]
pub type AuthorId = laravel::str::Uuid;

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

/// Whether `key` is an unsigned decimal of at most 19 digits that fits a signed 64-bit integer:
/// `"05"` fits, `"-1"`, `"1.0"` and `"9223372036854775808"` don't.
fn is_bigint(key: &str) -> bool {
    if key.is_empty() || key.len() > 19 || !key.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    key.len() < 19 || key <= "9223372036854775807"
}

/// `key` as a key of `T`: an integer key as text, leading zeros dropped (`"05"` → 5).
fn parse<T: std::str::FromStr>(key: &RefKey, bigint: bool) -> Option<T> {
    let text = key.to_string();
    if bigint && !is_bigint(&text) {
        return None;
    }
    text.parse().ok()
}

/// The author's stored key, or [`PostsError::UnsupportedKey`] when it doesn't fit this build's
/// author key type.
///
/// # Errors
///
/// [`PostsError::UnsupportedKey`].
pub fn author_id(author: &ModelRef) -> Result<AuthorId, PostsError> {
    parse(&author.id, author_key_type() == "bigint").ok_or_else(|| PostsError::UnsupportedKey(author.clone()))
}

/// A post, category or tag key from its text (a route segment, a reference), when it fits this
/// build's key type: leading zeros dropped on integers.
pub fn post_id(key: &str) -> Option<PostId> {
    parse(&RefKey::String(key.to_owned()), primary_key_type() == "bigint")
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

    #[test]
    fn bigint_shapes() {
        assert!(is_bigint("05"));
        assert!(is_bigint("9223372036854775807"));
        assert!(!is_bigint("9223372036854775808"));
        assert!(!is_bigint("-1"));
        assert!(!is_bigint(""));
        assert!(!is_bigint("1.0"));
    }

    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    #[test]
    fn author_keys_are_normalised() {
        assert_eq!(author_id(&ModelRef::new("user", "05")).ok(), Some(5));
        assert_eq!(author_id(&ModelRef::new("user", 7)).ok(), Some(7));
        assert!(author_id(&ModelRef::new("user", "abc")).is_err());
        assert_eq!(author_key_type(), "bigint");
    }

    #[cfg(not(any(feature = "ulid-ids", feature = "uuid-ids")))]
    #[test]
    fn post_keys_are_normalised() {
        assert_eq!(post_id("007"), Some(7));
        assert_eq!(post_id("x"), None);
        assert_eq!(text(&3), "3");
        assert_eq!(primary_key_type(), "bigint");
    }
}
