//! The service provider: config, the API, views, migrations, the command and the listeners.

use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;
use laravel::model::Model;
use media_library_for_rust_laravel::ModelRegistry;
use package_toolkit_for_rust_laravel::config::ConfigError;
use package_toolkit_for_rust_laravel::reference;
use serde::Serialize;

use crate::authors::Authors;
use crate::config::PostsConfig;
use crate::contract::PostsApi;
use crate::error::PostsError;
use crate::listeners;
use crate::manager::PostsManager;
use crate::models::{Category, Post, Tag};

laravel::db::migrations!(fn migrations = "database/migrations");

/// Registers the package: config, the [`PostsApi`], the `posts::meta` / `posts::json-ld` views,
/// the migrations, `posts:publish-scheduled`, the reports bridge and the media warm-up.
///
/// ```no_run
/// # use posts_for_rust_laravel::{Post, PostsServiceProvider};
/// # use approvals_for_rust_laravel::ApprovalsServiceProvider;
/// # use likes_for_rust_laravel::LikesServiceProvider;
/// # use media_library_for_rust_laravel::MediaLibraryServiceProvider;
/// # use reports_for_rust_laravel::ReportsServiceProvider;
/// # use sluggable_for_rust_laravel::SluggableServiceProvider;
/// # #[laravel::model::model(table = "users", morph = "user")] pub struct User { pub id: i64, pub name: String }
/// # impl posts_for_rust_laravel::SoftDeletable for User {}
/// # fn app(builder: laravel::foundation::ApplicationBuilder) -> laravel::foundation::ApplicationBuilder {
/// builder.with_providers(|providers| {
///     providers.add(SluggableServiceProvider::default());
///     providers.add(MediaLibraryServiceProvider::default().model::<Post>());
///     providers.add(LikesServiceProvider);
///     providers.add(ApprovalsServiceProvider::new()); // reports moderate through approvals
///     providers.add(ReportsServiceProvider::new().reportable::<Post>());
///     providers.add(PostsServiceProvider::new().author::<User>());
/// })
/// # }
/// ```
///
/// Posts own media buckets, so they must be registered with the media library's provider: the
/// application refuses to boot otherwise. Register the author models with
/// [`author`](Self::author) so the JSON-LD names the author.
#[derive(Debug, Clone, Default)]
pub struct PostsServiceProvider {
    authors: Authors,
}

impl PostsServiceProvider {
    /// The provider, with no author models.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `M` as a possible post author: the JSON-LD author name is read from its
    /// serialized `POSTS_JSON_LD_AUTHOR_ATTRIBUTE` field. [`SoftDeletable`](crate::SoftDeletable)
    /// says whether it is soft-deleted: a trashed author is left out, as PHP's `morphTo` hides it.
    #[must_use]
    pub fn author<M: crate::SoftDeletable + Serialize>(mut self) -> Self {
        self.authors.register::<M>();
        self
    }
}

impl ServiceProvider for PostsServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        package_toolkit_for_rust_laravel::configure(config, env);
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        reference::register_default(app);
        app.views()
            .namespace(crate::NAMESPACE, laravel::embed!("resources/views"));
        app.instance_as(Arc::new(PostsManager) as Arc<dyn PostsApi>);
        app.instance(self.authors.clone());
        app.discover(env!("CARGO_CRATE_NAME"));
        app.events().listen_at_dispatch(listeners::report_resolved);
        app.events().listen_at_dispatch(listeners::threshold_reached);
        app.events().listen_at_dispatch(listeners::post_published);
        sluggable_for_rust_laravel::observe::<Post>(app.events());
        sluggable_for_rust_laravel::observe::<Category>(app.events());
        sluggable_for_rust_laravel::observe::<Tag>(app.events());
        if app.config().section::<PostsConfig>().run_migrations {
            app.migrations().add(migrations());
        }
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let settings = app.config().section::<PostsConfig>().clone();
        settings.validate().map_err(PostsError::InvalidConfiguration)?;
        let registered = match laravel::resolve::<ModelRegistry>().await {
            Ok(registry) => registry.get(<Post as Model>::META.morph).is_some(),
            Err(_) => false,
        };
        if !registered {
            return Err(PostsError::InvalidConfiguration(ConfigError::invalid(
                "posts.media",
                "unregistered",
                "posts registered with the media library (MediaLibraryServiceProvider::default().model::<Post>())",
            ))
            .into());
        }
        Ok(())
    }
}
