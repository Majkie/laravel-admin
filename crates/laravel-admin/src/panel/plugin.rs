use std::future::Future;

use futures_util::future::BoxFuture;
use laravel::container::Container;
use serde_json::Value;

use crate::panel::Panel;

pub mod slots {
    pub const TOPBAR_END: &str = "topbar.end";
    pub const SIDEBAR_FOOTER: &str = "sidebar.footer";
    pub const PAGE_HEADER_ACTIONS: &str = "page.header.actions";
}

pub trait Plugin: Send + Sync + 'static {
    fn id(&self) -> &'static str;

    fn register(&self, panel: Panel) -> Panel {
        panel
    }

    fn boot(&self, panel: &Panel, app: &Container) -> impl Future<Output = laravel::Result<()>> + Send {
        let _ = (panel, app);
        async { Ok(()) }
    }
}

pub(crate) trait BootPlugin: Send + Sync {
    fn id(&self) -> &'static str;

    fn boot<'a>(&'a self, panel: &'a Panel, app: &'a Container) -> BoxFuture<'a, laravel::Result<()>>;
}

impl<P: Plugin> BootPlugin for P {
    fn id(&self) -> &'static str {
        Plugin::id(self)
    }

    fn boot<'a>(&'a self, panel: &'a Panel, app: &'a Container) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(Plugin::boot(self, panel, app))
    }
}

#[derive(Clone)]
pub(crate) struct Hook {
    pub slot: String,
    pub component: String,
    pub props: Value,
}

#[derive(Clone, Default)]
pub(crate) struct Assets {
    pub scripts: Vec<String>,
    pub styles: Vec<String>,
}

#[derive(Clone)]
pub(crate) struct Identity {
    pub id: String,
    pub domain: Option<String>,
    pub plugins: Vec<std::sync::Arc<dyn BootPlugin>>,
    pub hooks: Vec<Hook>,
    pub assets: Assets,
}

impl Default for Identity {
    fn default() -> Self {
        Self {
            id: crate::access::tokens::DEFAULT_PANEL.into(),
            domain: None,
            plugins: Vec::new(),
            hooks: Vec::new(),
            assets: Assets::default(),
        }
    }
}

impl Panel {
    #[must_use]
    pub fn id(mut self, id: impl Into<String>) -> Self {
        let id = id.into();
        assert!(
            !id.is_empty()
                && id
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_'),
            "a panel id is lowercase letters, digits, `-` and `_`, got `{id}`"
        );
        self.identity.id = id;
        self
    }

    #[must_use]
    pub fn domain(mut self, domain: impl Into<String>) -> Self {
        self.identity.domain = Some(domain.into());
        self
    }

    #[must_use]
    pub fn plugin<P: Plugin>(mut self, plugin: P) -> Self {
        let plugin = std::sync::Arc::new(plugin);
        assert!(
            !self.has_plugin(Plugin::id(plugin.as_ref())),
            "the panel `{}` already has the plugin `{}`",
            self.identity.id,
            Plugin::id(plugin.as_ref())
        );
        self.identity.plugins.push(plugin.clone());
        plugin.register(self)
    }

    #[must_use]
    pub fn has_plugin(&self, id: &str) -> bool {
        self.identity.plugins.iter().any(|plugin| plugin.id() == id)
    }

    #[must_use]
    pub fn render_hook(self, slot: impl Into<String>, component: impl Into<String>) -> Self {
        self.render_hook_with(slot, component, Value::Null)
    }

    #[must_use]
    pub fn render_hook_with(mut self, slot: impl Into<String>, component: impl Into<String>, props: Value) -> Self {
        self.identity.hooks.push(Hook {
            slot: slot.into(),
            component: component.into(),
            props,
        });
        self
    }

    #[must_use]
    pub fn script(mut self, url: impl Into<String>) -> Self {
        self.identity.assets.scripts.push(url.into());
        self
    }

    #[must_use]
    pub fn stylesheet(mut self, url: impl Into<String>) -> Self {
        self.identity.assets.styles.push(url.into());
        self
    }

    pub fn panel_id(&self) -> &str {
        &self.identity.id
    }

    pub(crate) fn host_pattern(&self) -> Option<&str> {
        self.identity.domain.as_deref()
    }

    pub(crate) fn scoped(&self, key: &str) -> String {
        if self.identity.id == crate::access::tokens::DEFAULT_PANEL {
            key.to_owned()
        } else {
            format!("{key}.{}", self.identity.id)
        }
    }

    pub(crate) async fn boot_plugins(&self, app: &Container) -> laravel::Result<()> {
        for plugin in &self.identity.plugins {
            plugin.boot(self, app).await?;
        }
        Ok(())
    }

    pub(crate) fn extensions_prop(&self) -> Value {
        let mut hooks = serde_json::Map::new();
        for hook in &self.identity.hooks {
            let entry = hooks
                .entry(hook.slot.clone())
                .or_insert_with(|| Value::Array(Vec::new()));
            if let Value::Array(list) = entry {
                list.push(serde_json::json!({ "component": hook.component, "props": hook.props }));
            }
        }
        serde_json::json!({
            "hooks": hooks,
            "assets": { "scripts": self.identity.assets.scripts, "styles": self.identity.assets.styles },
            "plugins": self.identity.plugins.iter().map(|plugin| plugin.id()).collect::<Vec<_>>(),
        })
    }
}

impl Panel {
    pub(crate) fn mark_current(&self) {
        if laravel::context::Context::current().is_some() {
            laravel::context::add_hidden(crate::uploads::PANEL_CONTEXT, &self.identity.id);
        }
    }
}

impl Panel {
    pub(crate) fn intended_key(&self) -> String {
        self.scoped(crate::auth::INTENDED)
    }
}
