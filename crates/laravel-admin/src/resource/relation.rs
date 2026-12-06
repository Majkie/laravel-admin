use std::any::Any;
use std::marker::PhantomData;
use std::sync::Arc;

use laravel::db::col;
use laravel::http::{Json, Request};
use laravel::model::{IntoKeys, ManyToMany, Model};
use laravel::prelude::Redirect;
use serde_json::{Value, json};

use crate::action::Action;
use crate::form::choice::{OptionsPage, Pivot, has_column, record, text};
use crate::form::{Form, MultiSelect};
use crate::panel::Panel;
use crate::resource::{BoxFuture, ErasedResource, Handle, Place, Resource, allow, resource_table};
use crate::table::Table;

/// The columns that label a record in the attach dialog, in order of preference.
const LABEL_COLUMNS: [&str; 4] = ["title", "name", "label", "email"];

/// A related resource managed from the parent's edit page, such as an author's posts.
///
/// Return relations from [`Resource::relations`].
pub struct Relation {
    label: Option<String>,
    nested: bool,
    read_only: bool,
    attach_label: Option<String>,
    target: Arc<dyn Target>,
}

/// An action of a relation's table, as the relation endpoint names it.
#[derive(Clone, Copy)]
pub(crate) struct RelationAction<'a> {
    /// The relation's URL segment.
    pub relation: &'a str,
    pub name: &'a str,
}

/// The parent record a relation's table belongs to.
#[derive(Clone)]
pub(crate) struct Owner {
    /// The parent record's URL, which its relations' endpoints live under.
    pub url: String,
    pub key: Value,
    pub model: Arc<dyn Any + Send + Sync>,
}

impl Owner {
    /// The URL the relation's actions are posted to as `{url}/{name}`.
    fn actions_url(&self, slug: &str) -> String {
        format!("{}/relations/{slug}/actions", self.url)
    }
}

impl Relation {
    /// The rows of resource `R` whose `foreign_key` column holds the parent's key.
    pub fn has_many<R: Resource>(foreign_key: impl Into<String>) -> Self {
        Self {
            label: None,
            nested: false,
            read_only: false,
            attach_label: None,
            target: Arc::new(HasMany::<R> {
                foreign_key: foreign_key.into(),
                resource: PhantomData,
            }),
        }
    }

    /// The rows of resource `R` that `relation`, such as `Tag::posts`, links to the parent through its join table.
    ///
    /// The join table and its columns come from the parent model's `#[belongs_to_many]` relation, which
    /// must point at `R`'s model. Write it as `Relation::belongs_to_many::<PostResource, _>(Tag::posts)`.
    ///
    /// The table has an **Attach** button above it, which opens a dialog with a searchable multi-select of
    /// the records that are not linked yet, and a **Detach** action on each row and on the selected rows,
    /// after a confirmation. They link and unlink only: the related records are never created or deleted
    /// here. Both need the parent's [`can_update`](Resource::can_update), which the edit page that shows the
    /// table needs already. Call [`read_only`](Self::read_only) to list the rows without them.
    pub fn belongs_to_many<R: Resource, P: Model>(
        relation: impl Fn(&P) -> ManyToMany<P, R::Model> + Copy + Send + Sync + 'static,
    ) -> Self
    where
        <R::Model as Model>::Key: IntoKeys<R::Model>,
    {
        Self {
            label: None,
            nested: false,
            read_only: false,
            attach_label: None,
            target: Arc::new(BelongsToMany::<R> {
                pivot: Pivot::new(relation),
                picker: Arc::new(move |label| MultiSelect::make("ids").relationship(relation, label)),
                resource: PhantomData,
            }),
        }
    }

    /// Lists a many-to-many relation's rows without the Attach button and the Detach actions.
    ///
    /// ```ignore
    /// Relation::belongs_to_many::<PostResource, _>(Tag::posts).read_only()
    /// ```
    ///
    /// On a has-many relation it hides the row, bulk and header actions that post to the parent.
    #[must_use]
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    /// The column of the related model the Attach dialog shows and searches, such as `"title"`.
    /// Defaults to the first of `title`, `name`, `label`, and `email` the model has, else its key.
    #[must_use]
    pub fn attach_label(mut self, column: impl Into<String>) -> Self {
        self.attach_label = Some(column.into());
        self
    }

    /// The heading of the relation's table. Defaults to the related resource's plural label.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Also serves the related resource's pages under the parent record, such as
    /// `/admin/authors/{author}/posts`, `/admin/authors/{author}/posts/create` and
    /// `/admin/authors/{author}/posts/{post}/edit`.
    ///
    /// The nested pages only list and reach the parent's rows, set the foreign key on create and hide
    /// it from the form, and need the parent's [`can_view`](Resource::can_view) (and
    /// [`can_update`](Resource::can_update) to write). The parent's pages list them as tabs, and the
    /// relation's table on the edit page links to them. The resource may also be registered on the
    /// panel at its own URL. Only one level is nested: a nested resource's own nested relations are
    /// not served.
    ///
    /// # Panics
    ///
    /// Panics for a many-to-many relation, which has no foreign key to scope and set.
    #[must_use]
    pub fn nested(mut self) -> Self {
        assert!(
            self.target.foreign_key().is_some(),
            "only a has_many relation can be nested"
        );
        self.nested = true;
        self
    }

    pub(crate) fn is_nested(&self) -> bool {
        self.nested
    }

    pub(crate) fn is_many_to_many(&self) -> bool {
        self.target.foreign_key().is_none()
    }

    pub(crate) fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// The URL segment of the nested pages: the related resource's slug.
    pub(crate) fn slug(&self) -> String {
        self.target.slug()
    }

    pub(crate) fn foreign_key(&self) -> Option<&str> {
        self.target.foreign_key()
    }

    pub(crate) fn resource(&self) -> Arc<dyn ErasedResource> {
        self.target.resource()
    }

    /// The tab and table heading.
    pub(crate) fn heading(&self) -> String {
        self.label.clone().unwrap_or_else(|| self.target.plural_label())
    }

    /// The relation as the edit page's `{ name, label, table, createUrl }` prop.
    ///
    /// Without `nested_links` the table links to the related resource's own pages instead of the
    /// nested ones under the parent record.
    pub(crate) async fn load(
        &self,
        panel: &Panel,
        request: &Request,
        owner: &Owner,
        nested_links: bool,
    ) -> laravel::Result<Value> {
        self.target.load(self, panel, request, owner, nested_links).await
    }

    /// Runs the table action `name` of the relation's table, which only covers the parent's rows.
    pub(crate) async fn run_action(
        &self,
        panel: &Panel,
        request: &Arc<Request>,
        owner: &Owner,
        name: &str,
    ) -> laravel::Result<Redirect> {
        self.target.run_action(self, panel, request, owner, name).await
    }

    /// Answers the search of a relationship field in the form of the relation table's action `name`.
    pub(crate) async fn action_options(
        &self,
        panel: &Panel,
        request: &Arc<Request>,
        owner: &Owner,
        name: &str,
        field: &str,
    ) -> laravel::Result<Json<OptionsPage>> {
        self.target
            .action_options(self, panel, request, owner, name, field)
            .await
    }
}

trait Target: Send + Sync {
    fn slug(&self) -> String;
    fn plural_label(&self) -> String;
    fn foreign_key(&self) -> Option<&str>;
    fn resource(&self) -> Arc<dyn ErasedResource>;
    fn load<'a>(
        &'a self,
        relation: &'a Relation,
        panel: &'a Panel,
        request: &'a Request,
        owner: &'a Owner,
        nested_links: bool,
    ) -> BoxFuture<'a, laravel::Result<Value>>;
    fn run_action<'a>(
        &'a self,
        relation: &'a Relation,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        owner: &'a Owner,
        name: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Redirect>>;
    fn action_options<'a>(
        &'a self,
        relation: &'a Relation,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        owner: &'a Owner,
        name: &'a str,
        field: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Json<OptionsPage>>>;
}

struct HasMany<R> {
    foreign_key: String,
    resource: PhantomData<fn() -> R>,
}

impl<R: Resource> HasMany<R> {
    /// The related resource's rows for the parent. Every row has the same value for the foreign key, so
    /// the table drops its filter and header actions, which act on the whole resource.
    ///
    /// A table that links to the nested pages posts its actions there; any other posts them to the
    /// parent's relation endpoint, so its actions and "select all" cover only the parent's rows.
    fn table(&self, relation: &Relation, panel: &Panel, owner: &Owner, nested_links: bool) -> (Table, String) {
        let nested = relation.nested && nested_links;
        let url = if nested {
            format!("{}/{}", owner.url, R::slug())
        } else {
            panel.resource_url::<R>()
        };
        let place = Place::scoped(url.clone(), &self.foreign_key, owner.key.clone());
        let table = resource_table::<R>(&place).name(R::slug());
        let table = if relation.read_only {
            table
                .actions(Vec::<Action>::new())
                .bulk_actions(Vec::<Action>::new())
                .header_actions(Vec::<Action>::new())
        } else {
            table
        };
        let table = if nested {
            table
        } else {
            table.actions_url(owner.actions_url(&R::slug()))
        };
        (table, url)
    }
}

impl<R: Resource> Target for HasMany<R> {
    fn slug(&self) -> String {
        R::slug()
    }

    fn plural_label(&self) -> String {
        R::plural_label()
    }

    fn foreign_key(&self) -> Option<&str> {
        Some(&self.foreign_key)
    }

    fn resource(&self) -> Arc<dyn ErasedResource> {
        Arc::new(Handle::<R>::new())
    }

    fn load<'a>(
        &'a self,
        relation: &'a Relation,
        panel: &'a Panel,
        request: &'a Request,
        owner: &'a Owner,
        nested_links: bool,
    ) -> BoxFuture<'a, laravel::Result<Value>> {
        Box::pin(async move {
            if !R::can_view_any(request).await? {
                return Ok(Value::Null);
            }
            let (table, url) = self.table(relation, panel, owner, nested_links);
            let table = table.load::<R::Model>(request).await?;
            let create_url = if relation.nested && nested_links {
                format!("{url}/create")
            } else {
                let key = form_urlencoded::byte_serialize(text(&owner.key).as_bytes()).collect::<String>();
                format!("{url}/create?{}={key}", self.foreign_key)
            };
            Ok(json!({
                "name": R::slug(),
                "label": relation.heading(),
                "table": table,
                "createUrl": R::can_create(request).await?.then_some(create_url),
            }))
        })
    }

    fn run_action<'a>(
        &'a self,
        relation: &'a Relation,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        owner: &'a Owner,
        name: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Redirect>> {
        Box::pin(async move {
            allow(R::can_view_any(request).await?)?;
            self.table(relation, panel, owner, false)
                .0
                .run_action::<R::Model>(name, request)
                .await
        })
    }

    fn action_options<'a>(
        &'a self,
        relation: &'a Relation,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        owner: &'a Owner,
        name: &'a str,
        field: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Json<OptionsPage>>> {
        Box::pin(async move {
            allow(R::can_view_any(request).await?)?;
            self.table(relation, panel, owner, false)
                .0
                .action_options(name, field, request)
                .await
        })
    }
}

/// Builds the attach dialog's multi-select for a label column.
type Picker = Arc<dyn Fn(&str) -> MultiSelect + Send + Sync>;

struct BelongsToMany<R> {
    pivot: Pivot,
    picker: Picker,
    resource: PhantomData<fn() -> R>,
}

impl<R: Resource> BelongsToMany<R> {
    /// The related resource's rows linked to the parent, with Attach and Detach unless read-only.
    fn table(&self, relation: &Relation, panel: &Panel, owner: &Owner) -> Table {
        let key = format!("{}.{}", R::Model::META.table, R::Model::META.key.name());
        let table = resource_table::<R>(&Place::top::<R>(panel))
            .name(R::slug())
            .scope(col(key).is_in(self.pivot.related_of(&owner.key)))
            .actions_url(owner.actions_url(&R::slug()))
            .header_actions(Vec::<Action>::new());
        if relation.read_only {
            return table;
        }
        assert!(
            self.pivot.parent_type() == (*owner.model).type_id(),
            "the relation `{}` belongs to a different model than the resource that lists it",
            R::slug()
        );
        table
            .header_actions([self.attach(relation, owner)])
            .append_actions([self.detach("detach", owner)], [self.detach("detach_selected", owner)])
    }

    /// The header action that links records chosen in a dialog. The dialog offers only records that
    /// are not linked yet, and rejects the ones that are.
    fn attach(&self, relation: &Relation, owner: &Owner) -> Action {
        let label = relation
            .attach_label
            .as_deref()
            .or_else(|| LABEL_COLUMNS.into_iter().find(|column| has_column::<R::Model>(column)))
            .unwrap_or_else(|| R::Model::META.key.name());
        let unlinked = !col(R::Model::META.key.name()).is_in(self.pivot.related_of(&owner.key));
        let field = (self.picker)(label).label(R::plural_label()).required().only(unlinked);
        let (pivot, parent) = (self.pivot.clone(), Arc::clone(&owner.model));
        let plural = crate::i18n::lang::resource_plural(R::slug(), R::plural_label());
        Action::make("attach")
            .label("Attach")
            .icon("plus")
            .modal_heading(crate::i18n::lang::with_label("relation.attach_title", &plural))
            .confirm_label("Attach")
            .success_message(crate::i18n::lang::with_label("relation.attached", &plural))
            .form(Form::make().field(field))
            .handle_header(move |data| {
                let (pivot, parent) = (pivot.clone(), Arc::clone(&parent));
                async move {
                    let keys = match data.get("ids") {
                        Some(Value::Array(keys)) => keys.clone(),
                        _ => Vec::new(),
                    };
                    pivot.attach(&*parent, keys).await
                }
            })
    }

    /// Unlinks the targeted records, after asking. The records themselves stay.
    fn detach(&self, name: &str, owner: &Owner) -> Action {
        let (pivot, parent) = (self.pivot.clone(), Arc::clone(&owner.model));
        let key = R::Model::META.key.name();
        let bulk = name != "detach";
        let plural = crate::i18n::lang::resource_plural(R::slug(), R::plural_label());
        Action::make(name)
            .label(if bulk { "Detach selected" } else { "Detach" })
            .icon("x")
            .color("red")
            .destructive()
            .modal_heading(if bulk {
                crate::i18n::lang::with_label("relation.detach_selected_confirm", &plural)
            } else {
                crate::i18n::lang::with_label(
                    "relation.detach_confirm",
                    &crate::i18n::lang::resource_label(R::slug(), R::label()),
                )
            })
            .modal_description("Only the link is removed; the records themselves stay.")
            .confirm_label("Detach")
            .success_message(crate::i18n::lang::with_label("relation.detached", &plural))
            .handle_all(move |models: Vec<R::Model>, _| {
                let (pivot, parent) = (pivot.clone(), Arc::clone(&parent));
                async move {
                    let keys = models
                        .iter()
                        .filter_map(|model| record(model).get(key).cloned())
                        .collect();
                    pivot.detach(&*parent, keys).await
                }
            })
    }
}

impl<R: Resource> Target for BelongsToMany<R> {
    fn slug(&self) -> String {
        R::slug()
    }

    fn plural_label(&self) -> String {
        R::plural_label()
    }

    fn foreign_key(&self) -> Option<&str> {
        None
    }

    fn resource(&self) -> Arc<dyn ErasedResource> {
        Arc::new(Handle::<R>::new())
    }

    fn load<'a>(
        &'a self,
        relation: &'a Relation,
        panel: &'a Panel,
        request: &'a Request,
        owner: &'a Owner,
        _nested_links: bool,
    ) -> BoxFuture<'a, laravel::Result<Value>> {
        Box::pin(async move {
            if !R::can_view_any(request).await? {
                return Ok(Value::Null);
            }
            let table = self.table(relation, panel, owner).load::<R::Model>(request).await?;
            Ok(json!({
                "name": R::slug(),
                "label": relation.heading(),
                "table": table,
                "createUrl": Value::Null,
            }))
        })
    }

    fn run_action<'a>(
        &'a self,
        relation: &'a Relation,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        owner: &'a Owner,
        name: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Redirect>> {
        Box::pin(async move {
            allow(R::can_view_any(request).await?)?;
            self.table(relation, panel, owner)
                .run_action::<R::Model>(name, request)
                .await
        })
    }

    fn action_options<'a>(
        &'a self,
        relation: &'a Relation,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        owner: &'a Owner,
        name: &'a str,
        field: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Json<OptionsPage>>> {
        Box::pin(async move {
            allow(R::can_view_any(request).await?)?;
            self.table(relation, panel, owner)
                .action_options(name, field, request)
                .await
        })
    }
}
