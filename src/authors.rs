//! The host models a post's author may be, registered with
//! [`PostsServiceProvider::author`](crate::PostsServiceProvider::author): the JSON-LD author name
//! is read from the loaded author (the PHP `morphTo` author).

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

use laravel::model::Model;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::error::PostsError;

type Loaded = Pin<Box<dyn Future<Output = laravel::Result<Option<Map<String, Value>>>> + Send>>;
type Loader = fn(String) -> Loaded;

/// The registered author models, by morph name.
#[derive(Debug, Clone, Default)]
pub struct Authors {
    loaders: BTreeMap<&'static str, Loader>,
}

fn load<M: Model + Serialize>(id: String) -> Loaded {
    Box::pin(async move {
        // A canonical integer is tried as one first (`"05"` stays text for string keys).
        let key = match package_toolkit_for_rust_laravel::reference::parse_int_key(&id) {
            Some(number) => serde_json::from_value::<M::Key>(serde_json::json!(number))
                .or_else(|_| serde_json::from_value::<M::Key>(serde_json::json!(id))),
            None => serde_json::from_value::<M::Key>(serde_json::json!(id)),
        };
        let Ok(key) = key else {
            return Ok(None);
        };
        let Some(model) = package_toolkit_for_rust_laravel::database::query::<M>()
            .find(key)
            .await?
        else {
            return Ok(None);
        };
        Ok(match serde_json::to_value(&model) {
            Ok(Value::Object(fields)) => Some(fields),
            _ => None,
        })
    })
}

impl Authors {
    /// Registers `M` as a possible author.
    pub fn register<M: Model + Serialize>(&mut self) {
        self.loaders.insert(M::META.morph, load::<M>);
    }

    /// Whether `morph` is registered.
    #[must_use]
    pub fn has(&self, morph: &str) -> bool {
        self.loaders.contains_key(morph)
    }

    /// The serialized fields of `author`, or `None` when its model isn't registered or the row is
    /// gone.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load(&self, author: &ModelRef) -> Result<Option<Map<String, Value>>, PostsError> {
        let Some(loader) = self.loaders.get(author.kind.as_str()) else {
            return Ok(None);
        };
        Ok(loader(author.id.to_string()).await?)
    }
}
