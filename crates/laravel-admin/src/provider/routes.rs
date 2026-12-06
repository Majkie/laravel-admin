use std::collections::HashSet;
use std::sync::Arc;

use laravel::auth::Authenticate;
use laravel::http::middleware::LimitUploads;
use laravel::prelude::*;

use crate::access::pages;
use crate::handlers::{self, Parent, RouteParams, Target};
use crate::page::ErasedPage;
use crate::panel::{Entry, Panel};
use crate::provider::RESERVED;
use crate::tenancy::ErasedTenantForm;
use crate::uploads;

pub(super) fn web_routes(route: &mut Router, panel: &Arc<Panel>, guest: bool) {
    route
        .middleware(crate::i18n::lang::Localize::new(Arc::clone(panel)))
        .group(|route| localized_routes(route, panel, guest));
}

fn localized_routes(route: &mut Router, panel: &Arc<Panel>, guest: bool) {
    let switcher = Arc::clone(panel);
    route.post(&panel.locale_url(), move |request: Request| {
        let panel = Arc::clone(&switcher);
        async move { crate::i18n::lang::switch(&panel, request).await }
    });
    panel.auth_routes(route, panel, true);
    if guest {
        routes(route, panel);
    } else if panel.auth_enabled() {
        route
            .middleware(crate::auth::RequireLogin::new(panel.login_url(), panel.intended_key()))
            .group(|route| routes(route, panel));
    } else {
        route.middleware(Authenticate).group(|route| routes(route, panel));
    }
}

/// Registers each route once, with explicit URLs, so a resource's record keys, custom pages and nested
/// resources never meet a wildcard: the router prefers a fixed segment (`create`, `actions`, a page's
/// slug) to a record key, and two routes that would be the same URL are a panic here.
struct Registry<'a> {
    route: &'a mut Router,
    seen: HashSet<String>,
}

impl Registry<'_> {
    fn claim(&mut self, method: &str, pattern: &str) {
        let mut normalized = String::new();
        let mut in_parameter = false;
        for c in pattern.chars() {
            match c {
                '{' => {
                    in_parameter = true;
                    normalized.push_str("{}");
                }
                '}' => in_parameter = false,
                _ if !in_parameter => normalized.push(c),
                _ => {}
            }
        }
        assert!(
            self.seen.insert(format!("{method} {normalized}")),
            "the admin panel has two routes for `{method} {pattern}`"
        );
    }
}

macro_rules! handle {
    ($registry:expr, $method:ident, $pattern:expr, $target:expr, $handler:ident) => {{
        let pattern: String = $pattern;
        $registry.claim(stringify!($method), &pattern);
        let target = $target.clone();
        $registry.route.$method(
            &pattern,
            move |Params(params): Params<RouteParams>, request: Request| {
                let target = target.clone();
                async move {
                    let request = target.panel.enter(params.tenant(), request).await?;
                    target.$handler(params, request).await
                }
            },
        );
    }};
    ($registry:expr, $method:ident, $pattern:expr, $target:expr, $handler:ident, $slug:expr) => {{
        let pattern: String = $pattern;
        $registry.claim(stringify!($method), &pattern);
        let target = $target.clone();
        let slug: String = $slug;
        $registry.route.$method(
            &pattern,
            move |Params(params): Params<RouteParams>, request: Request| {
                let (target, slug) = (target.clone(), slug.clone());
                async move {
                    let request = target.panel.enter(params.tenant(), request).await?;
                    target.$handler(&slug, params, request).await
                }
            },
        );
    }};
}

fn routes(route: &mut Router, panel: &Arc<Panel>) {
    let root = panel.base().to_owned();
    let base = if panel.tenancy().is_some() && !panel.tenants_by_domain() {
        format!("{root}/{{tenant}}")
    } else {
        root.clone()
    };
    if panel.tenancy().is_some() {
        let _ = panel.tenant_tables();
    }
    let mut registry = Registry {
        route,
        seen: HashSet::new(),
    };

    if panel.tenancy().is_some() {
        tenant_routes(&mut registry, panel, &root);
    }

    for (method, pattern) in crate::auth::claims(panel, true)
        .into_iter()
        .chain(crate::auth::claims(panel, false))
    {
        registry.claim(method, &pattern);
    }
    panel.auth_routes(registry.route, panel, false);

    let dashboard = if base.is_empty() { "/".to_owned() } else { base.clone() };
    registry.claim("get", &dashboard);
    registry.route.get(&dashboard, {
        let panel = Arc::clone(panel);
        move |Params(params): Params<RouteParams>, request: Request| {
            let panel = Arc::clone(&panel);
            async move {
                if !panel.on_tenant_host(&request).await? {
                    return Ok(Response::new(panel.home(request).await?));
                }
                let request = panel.enter(params.tenant(), request).await?;
                Ok::<_, laravel::Error>(Response::new(handlers::dashboard(&panel, request).await?))
            }
        }
    });

    if panel.has_database_notifications() {
        notification_routes(&mut registry, panel, &base);
    }
    if panel.broadcasts_notifications() || panel.live_options().is_some() {
        let pattern = format!("{root}/broadcasting/auth");
        registry.claim("post", &pattern);
        let mut channels = laravel::broadcast::Channels::default();
        if panel.broadcasts_notifications() {
            crate::notification::broadcast::register(&mut channels, panel);
        }
        if panel.live_options().is_some() {
            crate::live::register(&mut channels, panel);
        }
        registry.route.post(&pattern, channels);
    }

    upload_routes(&mut registry, panel, &base);
    search_route(&mut registry, panel, &base);
    if panel.has_ai() {
        ai_routes(&mut registry, panel, &base);
    }
    download_route(&mut registry, panel, &base);
    if panel.has_access_tokens() {
        token_routes(&mut registry, panel, &base);
    }

    for entry in panel.entries() {
        match entry {
            Entry::Page(page) => {
                if page.form_page().is_some() {
                    form_page_routes(&mut registry, panel, page, &base);
                }
                let pattern = format!("{base}/{}", page.slug());
                registry.claim("get", &pattern);
                let (panel, page) = (Arc::clone(panel), Arc::clone(page));
                registry.route.get(
                    &pattern,
                    move |Params(params): Params<RouteParams>, request: Request| {
                        let (panel, page) = (Arc::clone(&panel), Arc::clone(&page));
                        async move {
                            let request = panel.enter(params.tenant(), request).await?;
                            handlers::page(&panel, page.as_ref(), request).await
                        }
                    },
                );
            }
            Entry::Resource(resource) => {
                let prefix = format!("{base}/{}", resource.slug());
                let top = Target {
                    panel: Arc::clone(panel),
                    resource: Arc::clone(resource),
                    parent: None,
                };
                resource_routes(&mut registry, &top, &prefix, "key");
                for (path, child) in resource.nested() {
                    let nested = Target {
                        panel: Arc::clone(panel),
                        resource: child,
                        parent: Some(Arc::new(Parent {
                            resource: Arc::clone(resource),
                            path: path.clone(),
                        })),
                    };
                    resource_routes(&mut registry, &nested, &format!("{prefix}/{{key}}/{path}"), "child");
                }
            }
        }
    }
}

macro_rules! form_page_route {
    ($registry:expr, $panel:expr, $page:expr, $method:ident, $pattern:expr, |$p:ident, $form:ident, $request:ident, $params:ident| $body:expr) => {{
        let pattern: String = $pattern;
        $registry.claim(stringify!($method), &pattern);
        let (panel, page) = (Arc::clone($panel), Arc::clone($page));
        $registry.route.$method(
            &pattern,
            move |Params($params): Params<RouteParams>, request: Request| {
                let (panel, page) = (Arc::clone(&panel), Arc::clone(&page));
                async move {
                    let $request = panel.enter($params.tenant(), request).await?;
                    let $form = page.form_page().ok_or_else(|| laravel::abort(404))?;
                    let $p = &panel;
                    $body.await
                }
            },
        );
    }};
}

fn form_page_routes(registry: &mut Registry<'_>, panel: &Arc<Panel>, page: &Arc<dyn ErasedPage>, base: &str) {
    let prefix = format!("{base}/{}", page.slug());
    form_page_route!(
        registry,
        panel,
        page,
        post,
        prefix.clone(),
        |panel, form, request, _params| { form.save(panel, request) }
    );
    form_page_route!(
        registry,
        panel,
        page,
        post,
        format!("{prefix}/form-state"),
        |_panel, form, request, _params| { form.form_state(Arc::new(request)) }
    );
    form_page_route!(
        registry,
        panel,
        page,
        get,
        format!("{prefix}/options/{{field}}"),
        |_panel, form, request, params| { form.options(Arc::new(request), params.field()?) }
    );
    form_page_route!(
        registry,
        panel,
        page,
        post,
        format!("{prefix}/actions/{{name}}"),
        |_panel, form, request, params| { form.run_action(request, params.name()?) }
    );
}

fn search_route(registry: &mut Registry<'_>, panel: &Arc<Panel>, base: &str) {
    let pattern = format!("{base}/-/search");
    registry.claim("get", &pattern);
    registry.route.get(&pattern, {
        let panel = Arc::clone(panel);
        move |Params(params): Params<RouteParams>, request: Request| {
            let panel = Arc::clone(&panel);
            async move {
                let request = panel.enter(params.tenant(), request).await?;
                crate::global_search::run(&panel, request).await
            }
        }
    });
}

fn ai_routes(registry: &mut Registry<'_>, panel: &Arc<Panel>, base: &str) {
    let prefix = format!("{base}/{}", crate::ai::ROUTE);
    let chat = format!("{prefix}/chat");
    let records = format!("{prefix}/records/{{resource}}");
    let widgets = format!("{prefix}/widgets/{{widget}}");
    let conversations = format!("{prefix}/conversations");
    let conversation = format!("{conversations}/{{id}}");
    registry.claim("post", &chat);
    registry.claim("get", &records);
    registry.claim("get", &widgets);
    registry.claim("get", &conversations);
    registry.claim("get", &conversation);
    registry.claim("delete", &conversation);
    registry.route.post(&chat, ai_handler(panel, crate::ai::chat));
    registry.route.get(&records, ai_handler(panel, crate::ai::records));
    registry.route.get(&widgets, ai_handler(panel, crate::ai::widget));
    registry.route.get(&conversations, ai_handler(panel, crate::ai::index));
    registry.route.get(&conversation, ai_handler(panel, crate::ai::show));
    registry
        .route
        .delete(&conversation, ai_handler(panel, crate::ai::destroy));
}

fn ai_handler<F, Fut>(
    panel: &Arc<Panel>,
    handler: F,
) -> impl Fn(
    Params<crate::ai::Params>,
    laravel::axum::extract::Request,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = laravel::Result<Response>> + Send>>
+ Clone
+ Send
+ Sync
+ 'static
where
    F: Fn(Arc<Panel>, crate::ai::Params, laravel::axum::extract::Request) -> Fut + Clone + Send + Sync + 'static,
    Fut: std::future::Future<Output = laravel::Result<Response>> + Send + 'static,
{
    let panel = Arc::clone(panel);
    move |Params(params), request| {
        let (panel, handler) = (Arc::clone(&panel), handler.clone());
        Box::pin(handler(panel, params, request))
    }
}

/// `POST {path}/-/uploads` receives one file of an upload field and answers its token; `DELETE` discards a token's file.
fn upload_routes(registry: &mut Registry<'_>, panel: &Arc<Panel>, base: &str) {
    let pattern = format!("{base}/{}", uploads::ROUTE);
    registry.claim("post", &pattern);
    registry.claim("delete", &pattern);
    registry
        .route
        .post(&pattern, {
            let panel = Arc::clone(panel);
            move |Params(params): Params<RouteParams>, request: Request| {
                let panel = Arc::clone(&panel);
                async move {
                    let request = panel.enter(params.tenant(), request).await?;
                    uploads::receive(request).await
                }
            }
        })
        .middleware(LimitUploads::megabytes(panel.upload_megabytes().unwrap_or(16)));
    registry.route.delete(&pattern, {
        let panel = Arc::clone(panel);
        move |Params(params): Params<RouteParams>, request: Request| {
            let panel = Arc::clone(&panel);
            async move {
                let request = panel.enter(params.tenant(), request).await?;
                uploads::discard(request).await
            }
        }
    });
}

#[derive(serde::Deserialize)]
struct NotificationParams {
    id: i64,
    tenant: Option<String>,
}

/// The inbox endpoints, all JSON: `GET /notifications?before=`, `POST /notifications/read`,
/// `POST /notifications/{id}/read`, `DELETE /notifications` and `DELETE /notifications/{id}`. The
/// writes answer with the new unread count: `{ "unread": 2 }`.
fn notification_routes(registry: &mut Registry<'_>, panel: &Arc<Panel>, base: &str) {
    let prefix = format!("{base}/notifications");
    for (method, pattern) in [
        ("get", prefix.clone()),
        ("post", format!("{prefix}/read")),
        ("delete", prefix.clone()),
    ] {
        registry.claim(method, &pattern);
    }
    registry.claim("post", &format!("{prefix}/{{id}}/read"));
    registry.claim("delete", &format!("{prefix}/{{id}}"));

    let panel = Arc::clone(panel);
    registry.route.get(&prefix, {
        let panel = Arc::clone(&panel);
        move |Params(params): Params<RouteParams>, request: Request| {
            let panel = Arc::clone(&panel);
            async move {
                let request = panel.enter(params.tenant(), request).await?;
                let before = request.uri().query().and_then(|query| {
                    form_urlencoded::parse(query.as_bytes())
                        .find(|(name, _)| name == "before")
                        .and_then(|(_, value)| value.parse::<i64>().ok())
                });
                let inbox = panel.inbox(&Arc::new(request)).await?;
                Ok::<_, laravel::Error>(Json(inbox.page(before).await?))
            }
        }
    });
    registry.route.post(&format!("{prefix}/read"), {
        let panel = Arc::clone(&panel);
        move |Params(params): Params<RouteParams>, request: Request| {
            let panel = Arc::clone(&panel);
            async move {
                let request = panel.enter(params.tenant(), request).await?;
                let inbox = panel.inbox(&Arc::new(request)).await?;
                let change = inbox.mark_read(None).await?;
                inbox.changed(change).await
            }
        }
    });
    registry.route.post(&format!("{prefix}/{{id}}/read"), {
        let panel = Arc::clone(&panel);
        move |Params(params): Params<NotificationParams>, request: Request| {
            let panel = Arc::clone(&panel);
            async move {
                let request = panel.enter(params.tenant.as_deref(), request).await?;
                let inbox = panel.inbox(&Arc::new(request)).await?;
                let change = inbox.mark_read(Some(params.id)).await?;
                inbox.changed(change).await
            }
        }
    });
    registry.route.delete(&prefix, {
        let panel = Arc::clone(&panel);
        move |Params(params): Params<RouteParams>, request: Request| {
            let panel = Arc::clone(&panel);
            async move {
                let request = panel.enter(params.tenant(), request).await?;
                let inbox = panel.inbox(&Arc::new(request)).await?;
                let change = inbox.clear(None).await?;
                inbox.changed(change).await
            }
        }
    });
    registry.route.delete(&format!("{prefix}/{{id}}"), {
        move |Params(params): Params<NotificationParams>, request: Request| {
            let panel = Arc::clone(&panel);
            async move {
                let request = panel.enter(params.tenant.as_deref(), request).await?;
                let inbox = panel.inbox(&Arc::new(request)).await?;
                let change = inbox.clear(Some(params.id)).await?;
                inbox.changed(change).await
            }
        }
    });
}

#[derive(serde::Deserialize)]
struct RevealParams {
    id: String,
    tenant: Option<String>,
}

fn token_routes(registry: &mut Registry<'_>, panel: &Arc<Panel>, base: &str) {
    let prefix = format!("{base}/{}", pages::TOKENS_SLUG);
    registry.claim("post", &prefix);
    registry.claim("post", &format!("{prefix}/actions/{{name}}"));
    registry.claim("get", &format!("{prefix}/reveal/{{id}}"));
    registry.route.post(&prefix, {
        let panel = Arc::clone(panel);
        move |Params(params): Params<RouteParams>, request: Request| {
            let panel = Arc::clone(&panel);
            async move {
                let request = panel.enter(params.tenant(), request).await?;
                pages::create_token(&panel, request).await
            }
        }
    });
    registry.route.get(&format!("{prefix}/reveal/{{id}}"), {
        let panel = Arc::clone(panel);
        move |Params(params): Params<RevealParams>, request: Request| {
            let panel = Arc::clone(&panel);
            async move {
                let request = panel.enter(params.tenant.as_deref(), request).await?;
                pages::reveal_token(&panel, &params.id, request).await
            }
        }
    });
    registry.route.post(&format!("{prefix}/actions/{{name}}"), {
        let panel = Arc::clone(panel);
        move |Params(params): Params<RouteParams>, request: Request| {
            let panel = Arc::clone(&panel);
            async move {
                let request = panel.enter(params.tenant(), request).await?;
                pages::run_token_action(&panel, params.name()?, request).await
            }
        }
    });
}

fn download_route(registry: &mut Registry<'_>, panel: &Arc<Panel>, base: &str) {
    let pattern = format!("{base}/{}", crate::action::export::download::ROUTE);
    registry.claim("get", &pattern);
    registry.route.get(&pattern, {
        let panel = Arc::clone(panel);
        move |Params(params): Params<RouteParams>, request: Request| {
            let panel = Arc::clone(&panel);
            async move {
                let request = panel.enter(params.tenant(), request).await?;
                crate::action::export::download::serve(&panel, request).await
            }
        }
    });
    let pattern = format!("{base}/-/imports/{{id}}");
    registry.claim("get", &pattern);
    registry.route.get(&pattern, {
        let panel = Arc::clone(panel);
        move |Params(params): Params<ImportParams>, request: Request| {
            let panel = Arc::clone(&panel);
            async move {
                let request = panel.enter(params.tenant.as_deref(), request).await?;
                Ok::<_, laravel::Error>(Json(crate::action::import::status(&panel, request, params.id).await?))
            }
        }
    });
}

#[derive(serde::Deserialize)]
struct ImportParams {
    id: i64,
    tenant: Option<String>,
}

/// The routes outside a tenant: the panel path, which sends the user to a tenant, the registration page, and
/// the profile page of the current tenant.
fn tenant_routes(registry: &mut Registry<'_>, panel: &Arc<Panel>, root: &str) {
    let home = if root.is_empty() {
        "/".to_owned()
    } else {
        root.to_owned()
    };
    if !panel.tenants_by_domain() {
        registry.claim("get", &home);
        registry.route.get(&home, {
            let panel = Arc::clone(panel);
            move |request: Request| {
                let panel = Arc::clone(&panel);
                async move { panel.home(request).await }
            }
        });
    }

    let Some(tenancy) = panel.tenancy() else { return };
    if let Some(registration) = &tenancy.registration {
        let pattern = format!("{root}/new");
        registry.claim("get", &pattern);
        registry.claim("post", &pattern);
        tenant_form_routes(registry, panel, registration, &pattern, false);
        registry.route.get(&pattern, {
            let (panel, form) = (Arc::clone(panel), Arc::clone(registration));
            move |request: Request| {
                let (panel, form) = (Arc::clone(&panel), Arc::clone(&form));
                async move { form.show(&panel, &Arc::new(request)).await }
            }
        });
        registry.route.post(&pattern, {
            let (panel, form) = (Arc::clone(panel), Arc::clone(registration));
            move |request: Request| {
                let (panel, form) = (Arc::clone(&panel), Arc::clone(&form));
                async move { form.save(&panel, request).await }
            }
        });
    }
    if let Some(profile) = &tenancy.profile {
        let pattern = if panel.tenants_by_domain() {
            format!("{root}/tenant-profile")
        } else {
            format!("{root}/{{tenant}}/profile")
        };
        registry.claim("get", &pattern);
        registry.claim("put", &pattern);
        registry.route.get(&pattern, {
            let (panel, form) = (Arc::clone(panel), Arc::clone(profile));
            move |Params(params): Params<RouteParams>, request: Request| {
                let (panel, form) = (Arc::clone(&panel), Arc::clone(&form));
                async move {
                    let request = panel.enter(params.tenant(), request).await?;
                    form.show(&panel, &Arc::new(request)).await
                }
            }
        });
        registry.route.put(&pattern, {
            let (panel, form) = (Arc::clone(panel), Arc::clone(profile));
            move |Params(params): Params<RouteParams>, request: Request| {
                let (panel, form) = (Arc::clone(&panel), Arc::clone(&form));
                async move {
                    let request = panel.enter(params.tenant(), request).await?;
                    form.save(&panel, request).await
                }
            }
        });
        tenant_form_routes(registry, panel, profile, &pattern, true);
    }
}

fn tenant_form_routes(
    registry: &mut Registry<'_>,
    panel: &Arc<Panel>,
    form: &Arc<dyn ErasedTenantForm>,
    pattern: &str,
    in_tenant: bool,
) {
    macro_rules! route {
        ($method:ident, $path:expr, |$panel:ident, $form:ident, $request:ident, $params:ident| $body:expr) => {{
            let path = $path;
            registry.claim(stringify!($method), &path);
            registry.route.$method(&path, {
                let (panel, form) = (Arc::clone(panel), Arc::clone(form));
                move |Params($params): Params<RouteParams>, request: Request| {
                    let (panel, form) = (Arc::clone(&panel), Arc::clone(&form));
                    async move {
                        let $request = if in_tenant {
                            panel.enter($params.tenant(), request).await?
                        } else {
                            request
                        };
                        let ($panel, $form) = (&panel, &form);
                        $body.await
                    }
                }
            });
        }};
    }
    route!(
        post,
        format!("{pattern}/form-state"),
        |panel, form, request, _params| { form.form_state(panel, Arc::new(request)) }
    );
    route!(
        get,
        format!("{pattern}/options/{{field}}"),
        |panel, form, request, params| {
            let request = Arc::new(request);
            async move { form.options(panel, &request, params.field()?).await }
        }
    );
    route!(
        post,
        format!("{pattern}/create-option/{{field}}"),
        |panel, form, request, params| { form.create_option(panel, request, params.field()?) }
    );
    route!(
        post,
        format!("{pattern}/create-option/{{field}}/form-state"),
        |panel, form, request, params| { form.create_option_state(panel, Arc::new(request), params.field()?) }
    );
}

/// The routes of a resource under `prefix`, with `record` naming the parameter of a record's key.
fn resource_routes(registry: &mut Registry<'_>, target: &Target, prefix: &str, record: &str) {
    handle!(registry, get, prefix.to_owned(), target, index);
    handle!(registry, get, format!("{prefix}/create"), target, create);
    handle!(registry, post, prefix.to_owned(), target, store);
    handle!(registry, post, format!("{prefix}/actions/{{name}}"), target, run_action);
    handle!(registry, get, format!("{prefix}/options/{{field}}"), target, options);
    handle!(
        registry,
        get,
        format!("{prefix}/filter-options/{{filter}}"),
        target,
        filter_options
    );
    handle!(
        registry,
        get,
        format!("{prefix}/actions/{{name}}/options/{{field}}"),
        target,
        action_options
    );
    handle!(
        registry,
        post,
        format!("{prefix}/{{{record}}}/relations/{{relation}}/actions/{{name}}"),
        target,
        relation_action
    );
    handle!(
        registry,
        get,
        format!("{prefix}/{{{record}}}/relations/{{relation}}/actions/{{name}}/options/{{field}}"),
        target,
        relation_action_options
    );
    handle!(registry, post, format!("{prefix}/form-state"), target, form_state);
    handle!(
        registry,
        post,
        format!("{prefix}/create-option/{{field}}"),
        target,
        create_option
    );
    handle!(
        registry,
        post,
        format!("{prefix}/create-option/{{field}}/form-state"),
        target,
        create_option_state
    );
    handle!(
        registry,
        post,
        format!("{prefix}/actions/{{name}}/form-state"),
        target,
        action_form_state
    );
    handle!(
        registry,
        post,
        format!("{prefix}/{{{record}}}/form-state"),
        target,
        form_state
    );
    handle!(registry, get, format!("{prefix}/{{{record}}}/edit"), target, edit);
    handle!(registry, put, format!("{prefix}/{{{record}}}"), target, update);
    handle!(registry, delete, format!("{prefix}/{{{record}}}"), target, destroy);
    handle!(registry, get, format!("{prefix}/{{{record}}}"), target, view);
    for slug in target.resource.collection_slugs() {
        assert!(
            !slug.is_empty() && !slug.contains('/') && !RESERVED.contains(&slug.as_str()),
            "`{slug}` cannot be the slug of a collection page of `{}`",
            target.resource.slug()
        );
        handle!(registry, get, format!("{prefix}/{slug}"), target, collection_page, slug);
    }
    for slug in target.resource.record_slugs() {
        assert!(
            !slug.is_empty() && !slug.contains('/') && slug != "edit",
            "`{slug}` cannot be the slug of a record page of `{}`",
            target.resource.slug()
        );
        handle!(
            registry,
            get,
            format!("{prefix}/{{{record}}}/{slug}"),
            target,
            record_page,
            slug
        );
    }
}
