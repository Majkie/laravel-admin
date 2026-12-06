use std::future::Future;
use std::sync::Arc;

use laravel::http::Request;
use laravel::inertia;
use serde_json::{Map, Value};

use crate::panel::navigation::NavMeta;
use crate::resource::{BoxFuture, Handle, allow, render};

pub(crate) mod form;

/// A custom admin page rendered by an Inertia component that the application owns.
pub trait Page: Send + Sync + 'static {
    /// The URL after the panel path. It may have several segments, such as `"settings/billing"`.
    fn slug() -> String;

    fn title() -> String;

    /// The Inertia component, such as `"admin/Reports"`. Empty (the default) means the component named after
    /// the slug (`reports` is `admin/Reports`, `settings/billing` is `admin/settings/Billing`) for a plain
    /// page, and `"admin/FormPage"` for a [`FormPage`](crate::FormPage).
    fn component() -> String {
        String::new()
    }

    fn navigation_label() -> String {
        Self::title()
    }

    /// The heading the navigation item is listed under. Without one it joins the unlabelled group at the top.
    /// The order of the groups is set with [`Panel::navigation_groups`](crate::Panel::navigation_groups).
    fn navigation_group() -> Option<String> {
        None
    }

    /// A name from the frontend's icon registry, such as `"chart"` or `"settings"`.
    fn navigation_icon() -> Option<String> {
        None
    }

    /// Where the item sits in its group: lower first, then in registration order.
    fn navigation_sort() -> i32 {
        0
    }

    /// The slug of another page or resource to list this item under, as a child of that item.
    /// The breadcrumbs go through it too. See [`Resource::navigation_parent`](crate::Resource::navigation_parent).
    fn navigation_parent() -> Option<String> {
        None
    }

    /// Text shown next to the navigation item. Runs on every full page load of every admin page while the
    /// item is visible, so keep it to one cheap query.
    fn navigation_badge(request: &Request) -> impl Future<Output = laravel::Result<Option<String>>> + Send {
        let _ = request;
        async { Ok(None) }
    }

    /// Whether the page is listed in the navigation. It stays reachable; use [`can_view`](Self::can_view) to deny it.
    fn show_in_navigation(request: &Request) -> impl Future<Output = laravel::Result<bool>> + Send {
        let _ = request;
        async { Ok(true) }
    }

    /// Whether the request may open the page. Denied requests get a 403 and no navigation item.
    fn can_view(request: &Request) -> impl Future<Output = laravel::Result<bool>> + Send {
        let _ = request;
        async { Ok(true) }
    }

    /// Props merged into the page next to `admin`, `title` and `breadcrumbs`.
    fn props(request: &Request) -> impl Future<Output = laravel::Result<Map<String, Value>>> + Send {
        let _ = request;
        async { Ok(Map::new()) }
    }
}

pub(crate) fn component_of<P: Page>(fallback: Option<&str>) -> String {
    let named = P::component();
    if !named.is_empty() {
        return named;
    }
    if let Some(fallback) = fallback {
        return fallback.to_owned();
    }
    let slug = P::slug();
    let mut parts: Vec<String> = slug.split('/').map(str::to_owned).collect();
    if let Some(last) = parts.pop() {
        let studly: String = last
            .split(['-', '_'])
            .filter(|word| !word.is_empty())
            .map(|word| {
                let mut chars = word.chars();
                chars
                    .next()
                    .map(|first| first.to_uppercase().chain(chars).collect::<String>())
                    .unwrap_or_default()
            })
            .collect();
        parts.push(studly);
    }
    format!("admin/{}", parts.join("/"))
}

pub(crate) trait ErasedPage: Send + Sync {
    fn slug(&self) -> String;
    fn nav(&self) -> NavMeta;
    fn visible<'a>(&'a self, request: &'a Request) -> BoxFuture<'a, laravel::Result<bool>>;
    fn badge<'a>(&'a self, request: &'a Request) -> BoxFuture<'a, laravel::Result<Option<String>>>;
    fn show<'a>(
        &'a self,
        panel: &'a crate::panel::Panel,
        request: &'a Arc<Request>,
    ) -> BoxFuture<'a, laravel::Result<inertia::Page>>;

    fn form_page(&self) -> Option<&dyn crate::page::form::ErasedFormPage> {
        None
    }
}

impl<P: Page> ErasedPage for Handle<P> {
    fn slug(&self) -> String {
        P::slug()
    }

    fn nav(&self) -> NavMeta {
        NavMeta {
            slug: P::slug(),
            label: P::navigation_label(),
            group: P::navigation_group(),
            icon: P::navigation_icon(),
            sort: P::navigation_sort(),
            parent: P::navigation_parent(),
        }
    }

    fn visible<'a>(&'a self, request: &'a Request) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move { Ok(P::can_view(request).await? && P::show_in_navigation(request).await?) })
    }

    fn badge<'a>(&'a self, request: &'a Request) -> BoxFuture<'a, laravel::Result<Option<String>>> {
        Box::pin(P::navigation_badge(request))
    }

    fn show<'a>(
        &'a self,
        panel: &'a crate::panel::Panel,
        request: &'a Arc<Request>,
    ) -> BoxFuture<'a, laravel::Result<inertia::Page>> {
        Box::pin(async move {
            allow(P::can_view(request).await?)?;
            let mut props = P::props(request).await?;
            props.insert("title".into(), P::title().into());
            props.insert(
                "breadcrumbs".into(),
                panel.breadcrumbs(panel.parent_trail(P::navigation_parent()), &P::title()),
            );
            render(panel, request, &component_of::<P>(None), Value::Object(props)).await
        })
    }
}
