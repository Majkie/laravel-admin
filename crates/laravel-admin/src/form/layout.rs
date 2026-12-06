//! Form layout: [`Section`], [`Grid`], [`Fieldset`], and [`Tabs`] arrange fields without changing them.
//!
//! A form keeps every field in one flat list, so validation, defaults, and live updates find a field by its
//! name wherever the layout puts it. The layout is a separate tree of names the browser renders. A
//! component's [`visible_when`](Section::visible_when) condition applies to every field inside it, in the
//! browser and on the server: a field in a hidden section is not validated, and its value is ignored.
//!
//! ```ignore
//! Form::make().columns(2).schema([
//!     Section::make("Content")
//!         .description("What readers see.")
//!         .columns(2)
//!         .schema([
//!             TextInput::make("title").required().column_span_full().into(),
//!             TextInput::make("slug").into(),
//!             DatePicker::make("published_at").into(),
//!         ]),
//!     Section::make("Settings").collapsible().schema([Toggle::make("featured")]),
//! ])
//! ```

use serde::{Serialize, Serializer};

use super::{Component, Field};
use crate::form::condition::Condition as FormCondition;

/// How many columns of its parent's grid a field or component takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Span {
    /// This many columns, at most the grid's.
    Columns(u32),
    /// The whole row.
    Full,
}

impl Serialize for Span {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Columns(columns) => serializer.serialize_u32(*columns),
            Self::Full => serializer.serialize_str("full"),
        }
    }
}

/// One node of the layout tree, as the browser receives it: `{ type, name | heading, children, .. }`.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    #[serde(rename = "type")]
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    heading: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    columns: Option<u32>,
    #[serde(skip_serializing_if = "is_false")]
    collapsible: bool,
    #[serde(skip_serializing_if = "is_false")]
    collapsed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    column_span: Option<Span>,
    #[serde(skip_serializing_if = "Option::is_none")]
    visible_when: Option<FormCondition>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    children: Vec<Node>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tabs: Vec<TabNode>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    steps: Vec<StepNode>,
    #[serde(skip_serializing_if = "is_false")]
    skippable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_on: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    query_param: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StepNode {
    key: String,
    label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    columns: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    visible_when: Option<FormCondition>,
    children: Vec<Node>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TabNode {
    label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    columns: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    visible_when: Option<FormCondition>,
    children: Vec<Node>,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_false(flag: &bool) -> bool {
    !*flag
}

/// Moves the fields of `component` into `fields` and returns the layout node that places them.
///
/// `inherited` is the condition of the components around it, which each field is given too so the server
/// enforces it.
pub(super) fn adopt(fields: &mut Vec<Field>, component: Component, inherited: Option<&FormCondition>) -> Node {
    match component {
        Component::Field(field) => {
            let mut field = *field;
            field.visible_when = and(inherited, field.visible_when.take());
            let node = Node {
                kind: "field",
                name: Some(field.name.clone()),
                ..Node::default()
            };
            fields.push(field);
            node
        }
        Component::Section(Section(group)) => group.adopt("section", fields, inherited),
        Component::Grid(Grid(group)) => group.adopt("grid", fields, inherited),
        Component::Fieldset(Fieldset(group)) => group.adopt("fieldset", fields, inherited),
        Component::Wizard(wizard) => {
            let visible = and(inherited, wizard.visible_when.clone());
            let mut keys = Vec::new();
            let steps = wizard
                .steps
                .into_iter()
                .enumerate()
                .map(|(index, step)| {
                    let inside = and(visible.as_ref(), step.visible_when.clone());
                    let key = step_key(&step.label, index, &mut keys);
                    StepNode {
                        key,
                        label: step.label,
                        description: step.description,
                        icon: step.icon,
                        columns: step.columns,
                        visible_when: step.visible_when,
                        children: step
                            .children
                            .into_iter()
                            .map(|child| adopt(fields, child, inside.as_ref()))
                            .collect(),
                    }
                })
                .collect();
            Node {
                kind: "wizard",
                column_span: wizard.span,
                visible_when: wizard.visible_when,
                steps,
                skippable: wizard.skippable,
                start_on: wizard.start_on,
                query_param: wizard.query_param,
                ..Node::default()
            }
        }
        Component::Tabs(tabs) => {
            let visible = and(inherited, tabs.visible_when.clone());
            let tab_nodes = tabs
                .tabs
                .into_iter()
                .map(|tab| {
                    let inside = and(visible.as_ref(), tab.visible_when.clone());
                    TabNode {
                        label: tab.label,
                        icon: tab.icon,
                        columns: tab.columns,
                        visible_when: tab.visible_when,
                        children: tab
                            .children
                            .into_iter()
                            .map(|child| adopt(fields, child, inside.as_ref()))
                            .collect(),
                    }
                })
                .collect();
            Node {
                kind: "tabs",
                column_span: tabs.span,
                visible_when: tabs.visible_when,
                tabs: tab_nodes,
                ..Node::default()
            }
        }
    }
}

fn step_key(label: &str, index: usize, taken: &mut Vec<String>) -> String {
    let mut key = String::new();
    for word in label
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
    {
        if !key.is_empty() {
            key.push('-');
        }
        key.push_str(&word.to_lowercase());
    }
    if key.is_empty() || taken.contains(&key) {
        key = format!("{key}-{}", index + 1).trim_start_matches('-').to_owned();
    }
    taken.push(key.clone());
    key
}

fn and(outer: Option<&FormCondition>, inner: Option<FormCondition>) -> Option<FormCondition> {
    match (outer, inner) {
        (Some(outer), Some(inner)) => Some(outer.clone().and(inner)),
        (Some(outer), None) => Some(outer.clone()),
        (None, inner) => inner,
    }
}

/// Removes the field nodes named `name`, wherever they are nested.
pub(super) fn prune(nodes: &mut Vec<Node>, name: &str) {
    nodes.retain(|node| !(node.kind == "field" && node.name.as_deref() == Some(name)));
    for node in nodes {
        prune(&mut node.children, name);
        for tab in &mut node.tabs {
            prune(&mut tab.children, name);
        }
        for step in &mut node.steps {
            prune(&mut step.children, name);
        }
    }
}

/// What every grouping component holds.
#[derive(Debug, Clone, Default)]
struct Group {
    heading: Option<String>,
    description: Option<String>,
    icon: Option<String>,
    columns: Option<u32>,
    collapsible: bool,
    collapsed: bool,
    span: Option<Span>,
    visible_when: Option<FormCondition>,
    children: Vec<Component>,
}

impl Group {
    fn adopt(self, kind: &'static str, fields: &mut Vec<Field>, inherited: Option<&FormCondition>) -> Node {
        let inside = and(inherited, self.visible_when.clone());
        Node {
            kind,
            heading: self.heading,
            description: self.description,
            icon: self.icon,
            columns: self.columns,
            collapsible: self.collapsible,
            collapsed: self.collapsed,
            column_span: self.span,
            visible_when: self.visible_when,
            children: self
                .children
                .into_iter()
                .map(|child| adopt(fields, child, inside.as_ref()))
                .collect(),
            ..Node::default()
        }
    }
}

macro_rules! group_builder {
    ($name:ident) => {
        impl $name {
            /// The components inside, replacing any added before.
            #[must_use]
            pub fn schema<C: Into<Component>>(mut self, components: impl IntoIterator<Item = C>) -> Self {
                self.0.children = components.into_iter().map(Into::into).collect();
                self
            }

            /// Appends one field or component; use this to mix builders of different types.
            #[must_use]
            pub fn field(mut self, component: impl Into<Component>) -> Self {
                self.0.children.push(component.into());
                self
            }

            /// The columns of the grid inside, on a wide screen; one on a phone.
            #[must_use]
            pub fn columns(mut self, columns: u32) -> Self {
                self.0.columns = Some(columns.clamp(1, 6));
                self
            }

            /// How many columns of the parent's grid it takes.
            #[must_use]
            pub fn column_span(mut self, columns: u32) -> Self {
                self.0.span = Some(Span::Columns(columns.max(1)));
                self
            }

            /// Takes the whole row of the parent's grid.
            #[must_use]
            pub fn column_span_full(mut self) -> Self {
                self.0.span = Some(Span::Full);
                self
            }

            /// Shows the component, and its fields, only while `condition` holds; see
            /// [`Field::visible_when`].
            #[must_use]
            pub fn visible_when(mut self, condition: FormCondition) -> Self {
                self.0.visible_when = Some(condition);
                self
            }
        }
    };
}

/// A titled card of fields, optionally collapsible.
#[derive(Debug, Clone)]
pub struct Section(Group);

group_builder!(Section);

impl Section {
    pub fn make(heading: impl Into<String>) -> Self {
        Self(Group {
            heading: Some(heading.into()),
            ..Group::default()
        })
    }

    /// A line of text under the heading.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.0.description = Some(description.into());
        self
    }

    /// An icon from the frontend's icon registry, shown next to the heading.
    #[must_use]
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.0.icon = Some(icon.into());
        self
    }

    /// Lets the user fold the section. A section that holds an error opens by itself.
    #[must_use]
    pub fn collapsible(mut self) -> Self {
        self.0.collapsible = true;
        self
    }

    /// Starts a [`collapsible`](Self::collapsible) section folded.
    #[must_use]
    pub fn collapsed(mut self) -> Self {
        self.0.collapsible = true;
        self.0.collapsed = true;
        self
    }
}

/// Fields in a grid, without a card around them.
#[derive(Debug, Clone)]
pub struct Grid(Group);

group_builder!(Grid);

impl Grid {
    pub fn make(columns: u32) -> Self {
        Self(Group {
            columns: Some(columns.clamp(1, 6)),
            ..Group::default()
        })
    }
}

/// Fields grouped under a legend, with a thin border.
#[derive(Debug, Clone)]
pub struct Fieldset(Group);

group_builder!(Fieldset);

impl Fieldset {
    pub fn make(label: impl Into<String>) -> Self {
        Self(Group {
            heading: Some(label.into()),
            ..Group::default()
        })
    }
}

/// Fields on separate tabs. A tab that holds an error opens after a failed submit.
#[derive(Debug, Clone, Default)]
pub struct Tabs {
    tabs: Vec<Tab>,
    span: Option<Span>,
    visible_when: Option<FormCondition>,
}

impl Tabs {
    pub fn make() -> Self {
        Self::default()
    }

    /// The tabs, replacing any added before.
    #[must_use]
    pub fn tabs(mut self, tabs: impl IntoIterator<Item = Tab>) -> Self {
        self.tabs = tabs.into_iter().collect();
        self
    }

    /// Appends a tab.
    #[must_use]
    pub fn tab(mut self, tab: Tab) -> Self {
        self.tabs.push(tab);
        self
    }

    /// How many columns of the parent's grid the tabs take; the whole row by default.
    #[must_use]
    pub fn column_span(mut self, columns: u32) -> Self {
        self.span = Some(Span::Columns(columns.max(1)));
        self
    }

    /// Shows the tabs only while `condition` holds.
    #[must_use]
    pub fn visible_when(mut self, condition: FormCondition) -> Self {
        self.visible_when = Some(condition);
        self
    }
}

/// One tab of [`Tabs`].
#[derive(Debug, Clone)]
pub struct Tab {
    label: String,
    icon: Option<String>,
    columns: Option<u32>,
    visible_when: Option<FormCondition>,
    children: Vec<Component>,
}

impl Tab {
    pub fn make(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            columns: None,
            visible_when: None,
            children: Vec::new(),
        }
    }

    /// The components inside the tab.
    #[must_use]
    pub fn schema<C: Into<Component>>(mut self, components: impl IntoIterator<Item = C>) -> Self {
        self.children = components.into_iter().map(Into::into).collect();
        self
    }

    /// An icon from the frontend's icon registry.
    #[must_use]
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// The columns of the grid inside the tab.
    #[must_use]
    pub fn columns(mut self, columns: u32) -> Self {
        self.columns = Some(columns.clamp(1, 6));
        self
    }

    /// Shows the tab only while `condition` holds.
    #[must_use]
    pub fn visible_when(mut self, condition: FormCondition) -> Self {
        self.visible_when = Some(condition);
        self
    }
}

#[derive(Debug, Clone, Default)]
pub struct Wizard {
    steps: Vec<Step>,
    skippable: bool,
    start_on: Option<u32>,
    query_param: Option<String>,
    span: Option<Span>,
    visible_when: Option<FormCondition>,
}

impl Wizard {
    pub fn make(steps: impl IntoIterator<Item = Step>) -> Self {
        Self {
            steps: steps.into_iter().collect(),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn step(mut self, step: Step) -> Self {
        self.steps.push(step);
        self
    }

    #[must_use]
    pub fn skippable(mut self) -> Self {
        self.skippable = true;
        self
    }

    #[must_use]
    pub fn start_on(mut self, step: u32) -> Self {
        self.start_on = Some(step.max(1));
        self
    }

    #[must_use]
    pub fn query_param(mut self, name: impl Into<String>) -> Self {
        self.query_param = Some(name.into());
        self
    }

    #[must_use]
    pub fn column_span(mut self, columns: u32) -> Self {
        self.span = Some(Span::Columns(columns.max(1)));
        self
    }

    #[must_use]
    pub fn visible_when(mut self, condition: FormCondition) -> Self {
        self.visible_when = Some(condition);
        self
    }
}

#[derive(Debug, Clone)]
pub struct Step {
    label: String,
    description: Option<String>,
    icon: Option<String>,
    columns: Option<u32>,
    visible_when: Option<FormCondition>,
    children: Vec<Component>,
}

impl Step {
    pub fn make(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            description: None,
            icon: None,
            columns: None,
            visible_when: None,
            children: Vec::new(),
        }
    }

    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    #[must_use]
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    #[must_use]
    pub fn schema<C: Into<Component>>(mut self, components: impl IntoIterator<Item = C>) -> Self {
        self.children = components.into_iter().map(Into::into).collect();
        self
    }

    #[must_use]
    pub fn field(mut self, component: impl Into<Component>) -> Self {
        self.children.push(component.into());
        self
    }

    #[must_use]
    pub fn columns(mut self, columns: u32) -> Self {
        self.columns = Some(columns.clamp(1, 6));
        self
    }

    #[must_use]
    pub fn visible_when(mut self, condition: FormCondition) -> Self {
        self.visible_when = Some(condition);
        self
    }
}

impl From<Wizard> for Component {
    fn from(wizard: Wizard) -> Self {
        Self::Wizard(wizard)
    }
}

impl From<Section> for Component {
    fn from(section: Section) -> Self {
        Self::Section(section)
    }
}

impl From<Grid> for Component {
    fn from(grid: Grid) -> Self {
        Self::Grid(grid)
    }
}

impl From<Fieldset> for Component {
    fn from(fieldset: Fieldset) -> Self {
        Self::Fieldset(fieldset)
    }
}

impl From<Tabs> for Component {
    fn from(tabs: Tabs) -> Self {
        Self::Tabs(tabs)
    }
}
