use std::sync::{Arc, RwLock};

use crate::access::tokens::DEFAULT_PANEL;
use crate::panel::Panel;

#[derive(Clone, Default)]
pub struct Panels {
    entries: Arc<RwLock<Vec<Arc<Panel>>>>,
}

impl Panels {
    pub(crate) fn add(&self, panel: Arc<Panel>) {
        let mut entries = self.entries.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        assert!(
            panel.host_pattern().is_none() || !panel.tenants_by_domain(),
            "the admin panel `{}` cannot combine `domain` with `tenant_domain`",
            panel.panel_id()
        );
        for other in entries.iter() {
            assert!(
                other.panel_id() != panel.panel_id(),
                "two admin panels use the id `{}`: give one of them another with `Panel::id`",
                panel.panel_id()
            );
            assert!(
                other.base() != panel.base() || other.host_pattern() != panel.host_pattern(),
                "the admin panels `{}` and `{}` both live at `{}{}`: give one of them another `path` or `domain`",
                other.panel_id(),
                panel.panel_id(),
                panel.host_pattern().unwrap_or_default(),
                panel.base()
            );
        }
        entries.push(panel);
    }

    #[must_use]
    pub fn all(&self) -> Vec<Arc<Panel>> {
        self.entries
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<Arc<Panel>> {
        self.all().into_iter().find(|panel| panel.panel_id() == id)
    }

    #[must_use]
    pub fn fallback(&self) -> Option<Arc<Panel>> {
        let all = self.all();
        match all.as_slice() {
            [only] => Some(Arc::clone(only)),
            _ => all.into_iter().find(|panel| panel.panel_id() == DEFAULT_PANEL),
        }
    }

    #[must_use]
    pub fn find(&self, id: Option<&str>) -> Option<Arc<Panel>> {
        match id {
            Some(id) => self.get(id),
            None => self.fallback(),
        }
    }

    pub(crate) fn require(&self, id: &str) -> laravel::Result<Arc<Panel>> {
        self.get(id)
            .ok_or_else(|| laravel::Error::msg(format!("there is no admin panel with the id `{id}`")))
    }
}

pub(crate) fn default_id() -> String {
    DEFAULT_PANEL.into()
}

pub(crate) async fn current() -> laravel::Result<Arc<Panel>> {
    let panels = laravel::resolve::<Panels>().await?;
    panels.require(&crate::uploads::current_panel())
}
