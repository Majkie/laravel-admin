use std::future::Future;
use std::sync::Arc;

use laravel::http::Request;
use serde_json::{Map, Value};

use crate::resource::{BoxFuture, Resource};
use crate::support::text::humanize;

type CollectionProps =
    Arc<dyn Fn(Arc<Request>) -> BoxFuture<'static, laravel::Result<Map<String, Value>>> + Send + Sync>;
type RecordProps<M> =
    Arc<dyn Fn(Arc<Request>, M) -> BoxFuture<'static, laravel::Result<Map<String, Value>>> + Send + Sync>;

/// A page of a resource that is not about one record, such as `/admin/posts/import`.
///
/// Return them from [`Resource::collection_pages`]. The page needs [`Resource::can_view_any`] and
/// renders the Inertia component the application owns, with `title`, `resource`, `breadcrumbs`,
/// `admin` and the props the closure returns.
pub struct CollectionPage<R: Resource> {
    pub(crate) slug: String,
    pub(crate) component: String,
    pub(crate) label: String,
    pub(crate) props: Option<CollectionProps>,
    resource: std::marker::PhantomData<fn() -> R>,
}

impl<R: Resource> CollectionPage<R> {
    /// `slug` is the URL segment after the resource's, and `component` the Inertia component, such as `"admin/posts/Import"`.
    ///
    /// # Panics
    ///
    /// Panics when the panel is built and the slug is empty, has a slash, or is one of the resource's
    /// own segments (`create`, `actions`, `options`, `filter-options`).
    #[must_use]
    pub fn make(slug: impl Into<String>, component: impl Into<String>) -> Self {
        let slug = slug.into();
        Self {
            label: humanize(&slug),
            slug,
            component: component.into(),
            props: None,
            resource: std::marker::PhantomData,
        }
    }

    /// The page's title and breadcrumb. Defaults to the humanized slug.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Props merged into the page, computed for each request.
    #[must_use]
    pub fn props<F, Fut>(mut self, props: F) -> Self
    where
        F: Fn(Arc<Request>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Map<String, Value>>> + Send + 'static,
    {
        self.props = Some(Arc::new(move |request| Box::pin(props(request))));
        self
    }
}

/// A page about one record, such as `/admin/posts/{key}/analytics`, listed in the record's sub-navigation.
///
/// Return them from [`Resource::record_pages`]. The page needs [`Resource::can_view`] for the record
/// (a missing record is a 404) and renders the Inertia component the application owns, with `title`,
/// `resource`, `record` (`{ key, title }`), `breadcrumbs`, `subNavigation`, `admin` and the props the
/// closure returns.
pub struct RecordPage<R: Resource> {
    pub(crate) slug: String,
    pub(crate) component: String,
    pub(crate) label: String,
    pub(crate) icon: Option<String>,
    pub(crate) props: Option<RecordProps<R::Model>>,
}

impl<R: Resource> RecordPage<R> {
    /// `slug` is the URL segment after the record's key, and `component` the Inertia component.
    ///
    /// # Panics
    ///
    /// Panics when the panel is built and the slug is empty, has a slash, or is `edit`.
    #[must_use]
    pub fn make(slug: impl Into<String>, component: impl Into<String>) -> Self {
        let slug = slug.into();
        Self {
            label: humanize(&slug),
            slug,
            component: component.into(),
            icon: None,
            props: None,
        }
    }

    /// The tab's label, the page's title and its breadcrumb. Defaults to the humanized slug.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// A name from the frontend's icon registry for the tab.
    #[must_use]
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// Props merged into the page, computed from the request and the loaded record.
    #[must_use]
    pub fn props<F, Fut>(mut self, props: F) -> Self
    where
        F: Fn(Arc<Request>, R::Model) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Map<String, Value>>> + Send + 'static,
    {
        self.props = Some(Arc::new(move |request, model| Box::pin(props(request, model))));
        self
    }
}
