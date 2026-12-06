use std::future::Future;
use std::sync::Arc;

use laravel::http::Request;
use laravel::inertia::{self, Prop};

use super::{Widget, WidgetScope, error_widget, replay};
use crate::resource::BoxFuture;

type Load = Arc<dyn Fn(Request, WidgetScope) -> BoxFuture<'static, laravel::Result<Widget>> + Send + Sync>;
type Visible = Arc<dyn Fn(Request) -> BoxFuture<'static, bool> + Send + Sync>;

/// One dashboard widget that loads in its own request, so a slow widget never holds up the others.
///
/// ```ignore
/// panel.widget(
///     LazyWidget::make("latest_posts", |request, _| async move {
///         Ok(TableWidget::load::<Post>("Latest posts", table(), &request).await?.into())
///     })
///     .column_span(12),
/// )
/// ```
///
/// The page ships a placeholder of the widget's size, and the client fetches each widget as its own deferred
/// prop. A table widget's paging, sorting and search reload only that widget. The column spans set here win over
/// the ones on the widget the closure returns.
#[derive(Clone)]
pub struct LazyWidget {
    name: String,
    column_span: u8,
    column_span_md: Option<u8>,
    column_span_sm: Option<u8>,
    sort: i32,
    load: Load,
    visible: Option<Visible>,
}

impl std::fmt::Debug for LazyWidget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LazyWidget")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl LazyWidget {
    /// `name` identifies the widget and must be unique on the dashboard.
    pub fn make<F, Fut>(name: impl Into<String>, load: F) -> Self
    where
        F: Fn(Request, WidgetScope) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Widget>> + Send + 'static,
    {
        Self {
            name: name.into(),
            column_span: 12,
            column_span_md: None,
            column_span_sm: None,
            sort: 0,
            load: Arc::new(move |request, scope| Box::pin(load(request, scope))),
            visible: None,
        }
    }

    #[must_use]
    pub fn column_span(mut self, span: u8) -> Self {
        self.column_span = span.clamp(1, 12);
        self
    }

    #[must_use]
    pub fn column_span_md(mut self, span: u8) -> Self {
        self.column_span_md = Some(span.clamp(1, 12));
        self
    }

    #[must_use]
    pub fn column_span_sm(mut self, span: u8) -> Self {
        self.column_span_sm = Some(span.clamp(1, 12));
        self
    }

    /// Lower numbers come first; widgets with the same number keep the order they were added in.
    #[must_use]
    pub fn sort(mut self, sort: i32) -> Self {
        self.sort = sort;
        self
    }

    /// Leaves the widget out, and never runs its query, when the closure returns false.
    #[must_use]
    pub fn visible_when<F, Fut>(mut self, visible: F) -> Self
    where
        F: Fn(Request) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = bool> + Send + 'static,
    {
        self.visible = Some(Arc::new(move |request| Box::pin(visible(request))));
        self
    }

    pub(crate) fn sort_key(&self) -> i32 {
        self.sort
    }

    pub(crate) fn prop(&self) -> String {
        format!("widget_{}", self.name)
    }

    pub(crate) async fn is_visible(&self, request: &Request) -> bool {
        match &self.visible {
            Some(visible) => visible(replay(request)).await,
            None => true,
        }
    }

    pub(crate) fn slot(&self) -> serde_json::Value {
        serde_json::json!({
            "prop": self.prop(),
            "name": self.name,
            "columnSpan": self.column_span,
            "columnSpanMd": self.column_span_md,
            "columnSpanSm": self.column_span_sm,
        })
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn loaded(
        &self,
        request: &Request,
        scope: WidgetScope,
    ) -> impl Future<Output = Widget> + Send + 'static {
        let load = self.load.clone();
        let request = replay(request);
        let (name, span, md, sm) = (
            self.name.clone(),
            self.column_span,
            self.column_span_md,
            self.column_span_sm,
        );
        async move {
            let mut widget = match load(request, scope).await {
                Ok(widget) => widget,
                Err(error) => error_widget(&name, &error),
            };
            widget.column_span = span;
            widget.column_span_md = md;
            widget.column_span_sm = sm;
            widget.translated()
        }
    }

    pub(crate) fn defer(&self, request: &Request, scope: WidgetScope) -> Prop {
        let widget = self.loaded(request, scope);
        inertia::defer(async move || Ok::<_, laravel::Error>(widget.await)).group(self.prop())
    }
}
