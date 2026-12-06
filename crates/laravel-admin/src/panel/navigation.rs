use std::future::Future;
use std::sync::Arc;

use laravel::http::Request;
use serde::Serialize;
use serde_json::{Value, json};

use crate::resource::BoxFuture;

/// A custom link in the panel's navigation, such as a documentation site. See [`Panel::navigation_item`](crate::Panel::navigation_item).
#[derive(Debug, Clone)]
pub struct NavigationItem {
    label: String,
    url: String,
    icon: Option<String>,
    group: Option<String>,
    sort: i32,
    badge: Option<String>,
}

impl NavigationItem {
    #[must_use]
    pub fn make(label: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            url: url.into(),
            icon: None,
            group: None,
            sort: 0,
            badge: None,
        }
    }

    /// A name from the frontend's icon registry, such as `"file"` or `"users"`.
    #[must_use]
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// The group heading the link is listed under. Without one it joins the unlabelled group at the top.
    #[must_use]
    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// Where the link sits in its group: lower first, then in registration order.
    #[must_use]
    pub fn sort(mut self, sort: i32) -> Self {
        self.sort = sort;
        self
    }

    #[must_use]
    pub fn badge(mut self, badge: impl Into<String>) -> Self {
        self.badge = Some(badge.into());
        self
    }
}

/// The signed-in user shown in the sidebar footer. See [`Panel::user`](crate::Panel::user).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminUser {
    pub name: String,
    pub email: Option<String>,
    pub logout_url: Option<String>,
    pub profile_url: Option<String>,
    /// Whose inbox the bell shows. Not sent to the browser.
    #[serde(skip)]
    pub id: Option<String>,
}

impl AdminUser {
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            email: None,
            logout_url: None,
            profile_url: None,
            id: None,
        }
    }

    /// The user's id, which database notifications are stored under: the same value that
    /// [`Notification::send_to`](crate::Notification::send_to) takes from the user model's
    /// `auth_id`. Required for [`Panel::database_notifications`](crate::Panel::database_notifications).
    #[must_use]
    pub fn id(mut self, id: impl ToString) -> Self {
        self.id = Some(id.to_string());
        self
    }

    #[must_use]
    pub fn email(mut self, email: impl Into<String>) -> Self {
        self.email = Some(email.into());
        self
    }

    #[must_use]
    pub fn profile_url(mut self, url: impl Into<String>) -> Self {
        self.profile_url = Some(url.into());
        self
    }

    /// Where the sidebar's "Log out" entry goes. Without it the entry is not shown.
    #[must_use]
    pub fn logout_url(mut self, url: impl Into<String>) -> Self {
        self.logout_url = Some(url.into());
        self
    }
}

pub(crate) type UserLoader =
    Arc<dyn Fn(Arc<Request>) -> BoxFuture<'static, laravel::Result<Option<AdminUser>>> + Send + Sync>;

pub(crate) fn once_per_request(load: UserLoader) -> UserLoader {
    let cell = Arc::new(tokio::sync::OnceCell::<Option<AdminUser>>::new());
    Arc::new(move |request| {
        let (cell, load) = (cell.clone(), load.clone());
        Box::pin(async move { cell.get_or_try_init(|| load(request)).await.cloned() })
    })
}

pub(crate) fn user_loader<F, Fut>(load: F) -> UserLoader
where
    F: Fn(Arc<Request>) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<Option<AdminUser>>> + Send + 'static,
{
    Arc::new(move |request| Box::pin(load(request)))
}

/// What a resource or page says about its navigation item.
pub(crate) struct NavMeta {
    pub slug: String,
    pub label: String,
    pub group: Option<String>,
    pub icon: Option<String>,
    pub sort: i32,
    pub parent: Option<String>,
}

/// One item before nesting and grouping.
pub(crate) struct Candidate {
    pub id: Option<String>,
    pub label: String,
    pub url: String,
    pub icon: Option<String>,
    pub group: Option<String>,
    pub sort: i32,
    pub parent: Option<String>,
    pub badge: Option<String>,
    /// Active only on this exact path, as the dashboard is.
    pub exact: bool,
}

impl Candidate {
    pub fn link(item: &NavigationItem) -> Self {
        Self {
            id: None,
            label: item.label.clone(),
            url: item.url.clone(),
            icon: item.icon.clone(),
            group: item.group.clone(),
            sort: item.sort,
            parent: None,
            badge: item.badge.clone(),
            exact: false,
        }
    }
}

/// A breadcrumb or a tab: where it goes, and whether that is the current page is decided on output.
#[derive(Debug, Clone)]
pub(crate) struct Crumb {
    pub label: String,
    pub url: Option<String>,
}

impl Crumb {
    pub fn new(label: impl Into<String>, url: Option<String>) -> Self {
        Self {
            label: label.into(),
            url,
        }
    }
}

/// A tab of a record's sub-navigation.
#[derive(Debug, Clone)]
pub(crate) struct Tab {
    pub label: String,
    pub url: String,
    pub icon: Option<String>,
}

impl Tab {
    pub fn new(label: impl Into<String>, url: impl Into<String>, icon: Option<&str>) -> Self {
        Self {
            label: label.into(),
            url: url.into(),
            icon: icon.map(str::to_owned),
        }
    }
}

fn same(path: &str, url: &str) -> bool {
    path.trim_end_matches('/') == url.trim_end_matches('/')
}

fn contains(path: &str, url: &str) -> bool {
    path == url || path.strip_prefix(url).is_some_and(|rest| rest.starts_with('/'))
}

/// The tabs as `NavigationItem`s; the one with the longest URL that contains the current path is active.
pub(crate) fn sub_navigation(tabs: &[Tab], current: &str) -> Value {
    let current = current.trim_end_matches('/');
    let active = tabs
        .iter()
        .filter(|tab| contains(current, &tab.url))
        .map(|tab| tab.url.len())
        .max();
    Value::Array(
        tabs.iter()
            .map(|tab| {
                json!({
                    "label": tab.label,
                    "url": tab.url,
                    "active": Some(tab.url.len()) == active && contains(current, &tab.url),
                    "icon": tab.icon,
                    "badge": null,
                })
            })
            .collect(),
    )
}

struct Node {
    candidate: Candidate,
    order: usize,
    active: bool,
    children: Vec<Node>,
}

impl Node {
    fn to_json(&self) -> Value {
        let mut item = json!({
            "label": self.candidate.label,
            "url": self.candidate.url,
            "active": self.active || self.children.iter().any(Node::has_active),
            "icon": self.candidate.icon,
            "badge": self.candidate.badge,
        });
        if !self.children.is_empty() {
            item["children"] = self.children.iter().map(Node::to_json).collect();
        }
        item
    }

    fn has_active(&self) -> bool {
        self.active || self.children.iter().any(Node::has_active)
    }
}

/// Nests, sorts, and groups the candidates into the `navigation` prop.
///
/// A candidate whose `parent` names a candidate's `id` becomes its child; the parent's own page then
/// opens the list as "Overview", since the sidebar only expands a parent. Groups follow `group_order`,
/// then first appearance; ungrouped items come first. The active item is the one whose URL is the
/// longest that contains the current path.
pub(crate) fn assemble(candidates: Vec<Candidate>, group_order: &[String], current: &str) -> Value {
    let current = current.trim_end_matches('/');
    let matches = |candidate: &Candidate| {
        if candidate.exact {
            same(current, &candidate.url)
        } else {
            contains(current, &candidate.url)
        }
    };
    let longest = candidates
        .iter()
        .filter(|candidate| matches(candidate))
        .map(|candidate| candidate.url.len())
        .max();

    let mut nodes: Vec<Node> = candidates
        .into_iter()
        .enumerate()
        .map(|(order, candidate)| Node {
            active: matches(&candidate) && Some(candidate.url.len()) == longest,
            candidate,
            order,
            children: Vec::new(),
        })
        .collect();

    let ids: Vec<Option<String>> = nodes.iter().map(|node| node.candidate.id.clone()).collect();
    let mut top = Vec::new();
    let mut children: Vec<(usize, Node)> = Vec::new();
    for node in nodes.drain(..) {
        let parent = node.candidate.parent.as_ref().and_then(|parent| {
            ids.iter()
                .position(|id| id.as_ref() == Some(parent))
                .filter(|_| node.candidate.id.as_ref() != Some(parent))
        });
        match parent {
            Some(parent) => children.push((parent, node)),
            None => top.push(node),
        }
    }
    let mut top: Vec<(usize, Node)> = top.into_iter().map(|node| (node.order, node)).collect();
    for (parent_order, child) in children {
        if let Some((_, parent)) = top.iter_mut().find(|(order, _)| *order == parent_order) {
            parent.children.push(child);
        } else {
            top.push((child.order, child));
        }
    }
    let mut top: Vec<Node> = top.into_iter().map(|(_, node)| node).collect();
    for node in &mut top {
        if node.children.is_empty() {
            continue;
        }
        node.children.sort_by_key(|child| (child.candidate.sort, child.order));
        let overview = Node {
            candidate: Candidate {
                id: None,
                label: "Overview".into(),
                url: node.candidate.url.clone(),
                icon: None,
                group: None,
                sort: 0,
                parent: None,
                badge: None,
                exact: false,
            },
            order: node.order,
            active: node.active,
            children: Vec::new(),
        };
        node.active = false;
        node.children.insert(0, overview);
    }
    top.sort_by_key(|node| (node.candidate.sort, node.order));

    let mut groups: Vec<(Option<String>, Vec<Node>)> = vec![(None, Vec::new())];
    for name in group_order {
        groups.push((Some(name.clone()), Vec::new()));
    }
    for node in top {
        let position = groups.iter().position(|(name, _)| *name == node.candidate.group);
        match position {
            Some(position) => groups[position].1.push(node),
            None => groups.push((node.candidate.group.clone(), vec![node])),
        }
    }
    Value::Array(
        groups
            .into_iter()
            .filter(|(_, items)| !items.is_empty())
            .map(|(label, items)| json!({ "label": label, "items": items.iter().map(Node::to_json).collect::<Vec<_>>() }))
            .collect(),
    )
}

/// Breadcrumbs for the `breadcrumbs` prop: the dashboard, the trail, and the current page, which has no URL.
pub(crate) fn breadcrumbs(dashboard_url: &str, trail: Vec<Crumb>, current: &str) -> Value {
    let mut crumbs = vec![json!({ "label": "Dashboard", "url": dashboard_url })];
    crumbs.extend(
        trail
            .into_iter()
            .map(|crumb| json!({ "label": crumb.label, "url": crumb.url })),
    );
    crumbs.push(json!({ "label": current, "url": null }));
    Value::Array(crumbs)
}
