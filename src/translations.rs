//! Per-locale attributes (the PHP twin's `HasTranslatableAttributes`): each translatable column
//! holds one JSON map of locale → value, read for a locale through a fallback chain.

use laravel::db::Json;
use package_toolkit_for_rust_laravel::locale;
use sluggable_for_rust_laravel::LocaleMap;

use crate::config::PostsConfig;

/// A translatable column's stored value.
pub type Translations = Option<Json<LocaleMap>>;

/// A model with per-locale attributes. Implemented by [`Post`](crate::Post),
/// [`Category`](crate::Category) and [`Tag`](crate::Tag).
pub trait Translatable {
    /// The translatable attributes, by column name.
    const TRANSLATABLE: &'static [&'static str];

    /// The stored map of a translatable attribute (`None` for any other name).
    fn translation_column(&self, key: &str) -> Option<&Translations>;

    /// The stored map of a translatable attribute, to change it (`None` for any other name).
    fn translation_column_mut(&mut self, key: &str) -> Option<&mut Translations>;

    /// Whether `key` is a translatable attribute.
    fn is_translatable_attribute(key: &str) -> bool {
        Self::TRANSLATABLE.contains(&key)
    }

    /// The full locale → value map of a translatable attribute (empty when unset or unknown).
    fn translations(&self, key: &str) -> LocaleMap {
        self.translation_column(key)
            .and_then(Option::as_ref)
            .map_or_else(LocaleMap::new, |map| map.0.clone())
    }

    /// One locale's value. With `use_fallback` and no value in `locale`, the fallback locale
    /// (`TRANSLATABLE_FALLBACK_LOCALE`, else `POSTS_FALLBACK_LOCALE`, else the app's) is tried,
    /// then the lowest-sorting locale that holds a value; `""` when nothing is found.
    fn translation(&self, key: &str, locale: &str, use_fallback: bool) -> String {
        read(&self.translations(key), locale, use_fallback)
    }

    /// The value in the current locale, with fallback (the PHP `translate()` and magic
    /// `$post->title`).
    fn translate(&self, key: &str) -> String {
        self.translation(key, &locale::current(), true)
    }

    /// Sets one locale's value; a name that isn't translatable is ignored.
    fn set_translation(&mut self, key: &str, locale: &str, value: &str) -> &mut Self {
        if let Some(column) = self.translation_column_mut(key) {
            let mut map = column.take().map_or_else(LocaleMap::new, |map| map.0);
            map.insert(locale.to_owned(), value.to_owned());
            *column = Some(Json(map));
        }
        self
    }
}

/// One locale's value from `map` (see [`Translatable::translation`]).
pub(crate) fn read(map: &LocaleMap, locale: &str, use_fallback: bool) -> String {
    let value = map.get(locale).cloned().unwrap_or_default();
    if !value.is_empty() || !use_fallback {
        return value;
    }
    if let Some(fallback) = PostsConfig::current().translation_fallback_locale()
        && fallback != locale
        && let Some(found) = map.get(&fallback).filter(|found| !found.is_empty())
    {
        return found.clone();
    }
    // The lowest-sorting locale holding a value: the engine decides a JSON column's key order,
    // so the first key would make the visible translation engine-dependent.
    map.values().find(|found| !found.is_empty()).cloned().unwrap_or(value)
}

/// A translatable column's value from `(locale, value)` pairs, for `create!`, factories and
/// tests: `locale_map([("en", "Hello"), ("sk", "Ahoj")])`.
pub fn locale_map<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Json<LocaleMap> {
    Json(
        pairs
            .into_iter()
            .map(|(locale, value)| (locale.to_owned(), value.to_owned()))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_through_the_chain() {
        let titles = locale_map([("sk", "Ahoj"), ("de", "Hallo"), ("aa", "")]).0;
        assert_eq!(read(&titles, "sk", true), "Ahoj");
        assert_eq!(read(&titles, "en", true), "Hallo");
        assert_eq!(read(&titles, "en", false), "");
        assert_eq!(read(&titles, "aa", true), "Hallo");
        assert_eq!(read(&LocaleMap::new(), "en", true), "");
    }
}
