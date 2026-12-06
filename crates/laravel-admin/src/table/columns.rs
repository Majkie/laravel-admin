use laravel::model::{IntoKeys, ManyToMany, Model};
use laravel::validation::Rule;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::Summarize;
use crate::form::choice::{Choice, CountLoader, LabelsLoader, ParentLoader, Pivot, text};
use crate::support::text::humanize;
use crate::table::export;
use crate::table::inline::{Hooks, Inline, Kind};

/// A table column. Build custom column types with `Column::new("badge", "status")`.
#[derive(Debug, Clone, Serialize)]
pub struct Column {
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub label: String,
    pub sortable: bool,
    #[serde(skip)]
    pub searchable: bool,
    /// Lets the user show or hide the column from the table's "Columns" menu.
    #[serde(skip_serializing_if = "is_false")]
    pub toggleable: bool,
    /// Starts hidden; the user can show it from the "Columns" menu.
    #[serde(rename = "hiddenByDefault", skip_serializing_if = "is_false")]
    pub hidden_by_default: bool,
    /// Whether the cell edits the record in place.
    #[serde(
        serialize_with = "serialize_editable",
        rename = "editable",
        skip_serializing_if = "Option::is_none"
    )]
    pub(crate) inline: Option<Inline>,
    pub props: Map<String, Value>,
    #[serde(skip)]
    pub(crate) hooks: Hooks,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) summary: Option<Summarize>,
    #[serde(skip)]
    pub(super) parents: Option<ParentLoader>,
    #[serde(skip)]
    pub(super) counts: Option<CountLoader>,
    #[serde(skip)]
    pub(super) related: Option<LabelsLoader>,
    #[serde(skip)]
    pub(crate) export: export::ColumnExport,
}

impl Column {
    /// A column rendered by the frontend component registered for `kind`.
    pub fn new(kind: impl Into<String>, name: impl Into<String>) -> Self {
        let name = name.into();
        Self {
            kind: kind.into(),
            label: humanize(&name),
            name,
            sortable: false,
            searchable: false,
            toggleable: false,
            hidden_by_default: false,
            inline: None,
            props: Map::new(),
            hooks: Hooks::default(),
            summary: None,
            parents: None,
            counts: None,
            related: None,
            export: export::ColumnExport::default(),
        }
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Lets the request sort by this column with `?sort=name` or `?sort=-name`.
    #[must_use]
    pub fn sortable(mut self) -> Self {
        self.sortable = true;
        self
    }

    /// Includes this column in the table search.
    #[must_use]
    pub fn searchable(mut self) -> Self {
        self.searchable = true;
        self
    }

    /// Shows `label_column` of the parent `P` that this column's foreign key points to.
    #[must_use]
    pub fn relationship<P: Model + Serialize>(mut self, label_column: &str) -> Self {
        self.parents = Some(ParentLoader::new::<P>(label_column));
        self
    }

    /// Shows how many rows of `C` point at each row through its `foreign_key` column.
    ///
    /// The counts of a page load with one grouped query, and sorting orders by the count.
    #[must_use]
    pub fn counts<C: Model>(mut self, foreign_key: &str) -> Self {
        self.counts = Some(CountLoader::new::<C>(foreign_key));
        self
    }

    /// Shows how many rows `relation`, such as `Post::tags`, links to each row, counted in its join table.
    ///
    /// The counts of a page load with one grouped query, and sorting orders by the count.
    #[must_use]
    pub fn count_related<P: Model, N: Model, F>(mut self, relation: F) -> Self
    where
        F: Fn(&P) -> ManyToMany<P, N> + Copy + Send + Sync + 'static,
        N::Key: IntoKeys<N>,
    {
        self.counts = Some(CountLoader::pivot(&Pivot::new(relation)));
        self
    }

    /// Lists the `label_column` of the rows `relation`, such as `Post::tags`, links to each row.
    ///
    /// The labels of a page load with one query. Render them with a column type that takes a list, such as
    /// [`BadgesColumn`].
    #[must_use]
    pub fn many_to_many<P: Model, N: Model, F>(mut self, relation: F, label_column: &str) -> Self
    where
        F: Fn(&P) -> ManyToMany<P, N> + Copy + Send + Sync + 'static,
        N::Key: IntoKeys<N>,
    {
        self.related = Some(LabelsLoader::new(relation, label_column));
        self
    }

    /// Sets a component-specific prop, sent to the frontend as `props[key]`.
    #[must_use]
    pub fn prop(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.props.insert(key.into(), value.into());
        self
    }

    /// Lets the user show or hide the column from the table's "Columns" menu. The choice is remembered per
    /// table in the browser.
    #[must_use]
    pub fn toggleable(mut self) -> Self {
        self.toggleable = true;
        self
    }

    /// Hides the column until the user shows it from the "Columns" menu; also makes it
    /// [`toggleable`](Self::toggleable).
    #[must_use]
    pub fn hidden_by_default(mut self) -> Self {
        self.toggleable = true;
        self.hidden_by_default = true;
        self
    }

    /// Aligns the cell and its heading to the end of the cell, as numbers usually are.
    #[must_use]
    pub fn align_end(self) -> Self {
        self.prop("align", "end")
    }

    /// Whether the column edits the record in place.
    pub(crate) fn is_relationship(&self) -> bool {
        self.parents.is_some()
    }

    pub(crate) fn is_editable(&self) -> bool {
        self.inline.is_some()
    }

    fn editable(mut self, inline: Inline) -> Self {
        self.inline = Some(inline);
        self
    }

    fn with_inline(mut self, change: impl FnOnce(&mut Inline, &str)) -> Self {
        if let Some(inline) = &mut self.inline {
            change(inline, &self.name);
        }
        self
    }

    fn with_hooks(mut self, change: impl FnOnce(&mut Hooks, &str)) -> Self {
        change(&mut self.hooks, &self.name);
        self
    }

    /// Allows an in-place edit only when `check` resolves to true for the record; see [`ToggleColumn::authorize`].
    #[must_use]
    pub(crate) fn authorize_edit<M, F>(self, check: F) -> Self
    where
        M: Model,
        F: for<'a> Fn(&'a laravel::http::Request, &'a M) -> crate::resource::BoxFuture<'a, laravel::Result<bool>>
            + Send
            + Sync
            + 'static,
    {
        self.with_inline(|inline, name| inline.authorize::<M, F>(name, check))
    }
}

pub(super) fn is_false(flag: &bool) -> bool {
    !*flag
}

fn serialize_editable<S: serde::Serializer>(_: &Option<Inline>, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_bool(true)
}

macro_rules! column_builder {
    ($name:ident) => {
        impl $name {
            #[must_use]
            pub fn label(self, label: impl Into<String>) -> Self {
                Self(self.0.label(label))
            }

            #[must_use]
            pub fn sortable(self) -> Self {
                Self(self.0.sortable())
            }

            #[must_use]
            pub fn searchable(self) -> Self {
                Self(self.0.searchable())
            }

            /// Shows `label_column` of the parent `P` that this column's foreign key points to.
            #[must_use]
            pub fn relationship<P: Model + Serialize>(self, label_column: &str) -> Self {
                Self(self.0.relationship::<P>(label_column))
            }

            /// Shows how many rows of `C` point at each row through its `foreign_key` column.
            #[must_use]
            pub fn counts<C: Model>(self, foreign_key: &str) -> Self {
                Self(self.0.counts::<C>(foreign_key))
            }

            /// Shows how many rows `relation`, such as `Post::tags`, links to each row.
            #[must_use]
            pub fn count_related<P: Model, N: Model, F>(self, relation: F) -> Self
            where
                F: Fn(&P) -> ManyToMany<P, N> + Copy + Send + Sync + 'static,
                N::Key: IntoKeys<N>,
            {
                Self(self.0.count_related(relation))
            }

            /// Lets the user show or hide the column from the table's "Columns" menu.
            #[must_use]
            pub fn toggleable(self) -> Self {
                Self(self.0.toggleable())
            }

            /// Hides the column until the user shows it from the "Columns" menu.
            #[must_use]
            pub fn hidden_by_default(self) -> Self {
                Self(self.0.hidden_by_default())
            }

            /// Aligns the cell and its heading to the end of the cell.
            #[must_use]
            pub fn align_end(self) -> Self {
                Self(self.0.align_end())
            }

            /// Leaves the column out of exports when `false`. Columns are exported by default.
            #[must_use]
            pub fn exportable(self, exportable: bool) -> Self {
                Self(self.0.exportable(exportable))
            }

            /// Formats the column's value for exports.
            #[must_use]
            pub fn export_using<T: Into<Value>>(self, format: impl Fn(&Value) -> T + Send + Sync + 'static) -> Self {
                Self(self.0.export_using(format))
            }

            /// Shows a [`Summarize`] value of the column in the table's footer.
            #[must_use]
            pub fn summarize(self, summary: Summarize) -> Self {
                Self(self.0.summarize(summary))
            }
        }

        impl From<$name> for Column {
            fn from(column: $name) -> Self {
                column.0
            }
        }
    };
}

/// A column that shows a value as text.
#[derive(Debug, Clone)]
pub struct TextColumn(Column);

column_builder!(TextColumn);

impl TextColumn {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Column::new("text", name))
    }

    /// Formats a number as an amount of `currency`, an ISO 4217 code such as `"USD"`.
    #[must_use]
    pub fn money(self, currency: impl Into<String>) -> Self {
        Self(
            self.0
                .prop("format", "money")
                .prop("currency", currency.into())
                .align_end(),
        )
    }

    /// Like [`money`](Self::money) for an amount stored in the smallest unit, such as cents.
    #[must_use]
    pub fn money_cents(self, currency: impl Into<String>) -> Self {
        Self(self.money(currency).0.prop("divideBy", 100))
    }

    /// Formats a number with the user's thousands separators and `decimals` digits after the point.
    #[must_use]
    pub fn numeric(self, decimals: u32) -> Self {
        Self(self.0.prop("format", "number").prop("decimals", decimals).align_end())
    }

    /// Shows a timestamp as a date, `2026-12-02`.
    #[must_use]
    pub fn date(self) -> Self {
        Self(self.0.prop("format", "date"))
    }

    /// Shows a timestamp as a date and time in the panel's time zone, `2026-12-02 10:30`.
    #[must_use]
    pub fn date_time(self) -> Self {
        Self(self.0.prop("format", "datetime"))
    }

    /// Shows the time in the IANA zone `timezone`, such as `Europe/Berlin`, instead of the panel's.
    ///
    /// # Panics
    ///
    /// Panics when `timezone` is not a known zone.
    #[must_use]
    pub fn timezone(self, timezone: impl Into<String>) -> Self {
        Self(self.0.prop("timezone", crate::i18n::timezone::checked(timezone)))
    }

    /// Shows the time in the browser's own zone.
    #[must_use]
    pub fn browser_timezone(self) -> Self {
        Self(self.0.prop("timezone", crate::i18n::timezone::BROWSER))
    }

    /// Shows a timestamp relative to now, such as "3 hours ago", with the exact time as its tooltip.
    #[must_use]
    pub fn since(self) -> Self {
        Self(self.0.prop("format", "since"))
    }

    /// Cuts the text after `characters`, with the whole text as the tooltip.
    #[must_use]
    pub fn limit(self, characters: usize) -> Self {
        Self(self.0.prop("limit", characters))
    }

    /// Adds a button that copies the value.
    #[must_use]
    pub fn copyable(self) -> Self {
        Self(self.0.prop("copyable", true))
    }

    /// Lets long text wrap onto several lines instead of staying on one.
    #[must_use]
    pub fn wrap(self) -> Self {
        Self(self.0.prop("wrap", true))
    }

    /// A line of smaller text under the value, the same for every row.
    #[must_use]
    pub fn description(self, text: impl Into<String>) -> Self {
        Self(self.0.prop("description", text.into()))
    }

    /// A line of smaller text under the value, computed from each record. Return `None` for none.
    ///
    /// ```ignore
    /// TextColumn::make("title").description_using(|post: &Post| post.slug.clone())
    /// ```
    #[must_use]
    pub fn description_using<M: Model, T: Into<Option<String>>>(
        self,
        text: impl Fn(&M) -> T + Send + Sync + 'static,
    ) -> Self {
        Self(
            self.0
                .with_hooks(|hooks, name| hooks.description::<M>(name, move |model| text(model).into())),
        )
    }

    /// Makes the value a link to the URL computed from each record. Return `None` for no link.
    ///
    /// ```ignore
    /// TextColumn::make("title").url(|post: &Post| format!("/posts/{}", post.id))
    /// ```
    #[must_use]
    pub fn url<M: Model, T: Into<Option<String>>>(self, url: impl Fn(&M) -> T + Send + Sync + 'static) -> Self {
        Self(
            self.0
                .with_hooks(|hooks, name| hooks.url::<M>(name, move |model| url(model).into())),
        )
    }

    /// Opens the [`url`](Self::url) in a new tab.
    #[must_use]
    pub fn url_in_new_tab(self) -> Self {
        Self(self.0.prop("newTab", true))
    }
}

/// A column that shows a value as a colored badge.
#[derive(Debug, Clone)]
pub struct BadgeColumn(Column);

column_builder!(BadgeColumn);

impl BadgeColumn {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Column::new("badge", name).prop("colors", Map::new()))
    }

    /// Maps values to `gray`, `green`, `yellow`, `red`, or `blue`.
    #[must_use]
    pub fn colors<V: Into<String>, C: Into<String>>(self, colors: impl IntoIterator<Item = (V, C)>) -> Self {
        let colors: Map<String, Value> = colors
            .into_iter()
            .map(|(value, color)| (value.into(), Value::String(color.into())))
            .collect();
        Self(self.0.prop("colors", colors))
    }
}

/// A column that lists the labels of a many-to-many relation as badges, with `+N` for the rest.
#[derive(Debug, Clone)]
pub struct BadgesColumn(Column);

column_builder!(BadgesColumn);

impl BadgesColumn {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Column::new("badges", name).prop("max", 3))
    }

    /// Lists the `label_column` of the rows `relation`, such as `Post::tags`, links to each row.
    ///
    /// The labels of a page load with one query, whatever the number of rows.
    #[must_use]
    pub fn many_to_many<P: Model, N: Model, F>(self, relation: F, label_column: &str) -> Self
    where
        F: Fn(&P) -> ManyToMany<P, N> + Copy + Send + Sync + 'static,
        N::Key: IntoKeys<N>,
    {
        Self(self.0.many_to_many(relation, label_column))
    }

    /// How many badges to show before `+N`. Defaults to 3.
    #[must_use]
    pub fn max_shown(self, max: usize) -> Self {
        Self(self.0.prop("max", max))
    }
}

/// A column that shows a boolean as a yes/no mark.
#[derive(Debug, Clone)]
pub struct BooleanColumn(Column);

column_builder!(BooleanColumn);

impl BooleanColumn {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Column::new("boolean", name))
    }
}

/// A column that shows a timestamp as a date.
#[derive(Debug, Clone)]
pub struct DateColumn(Column);

column_builder!(DateColumn);

impl DateColumn {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Column::new("date", name).prop("format", "date"))
    }

    #[must_use]
    pub fn date(self) -> Self {
        Self(self.0.prop("format", "date"))
    }

    #[must_use]
    pub fn date_time(self) -> Self {
        Self(self.0.prop("format", "datetime"))
    }

    /// Shows the time in the IANA zone `timezone`, such as `Europe/Berlin`, instead of the panel's.
    ///
    /// # Panics
    ///
    /// Panics when `timezone` is not a known zone.
    #[must_use]
    pub fn timezone(self, timezone: impl Into<String>) -> Self {
        Self(self.0.prop("timezone", crate::i18n::timezone::checked(timezone)))
    }

    /// Shows the time in the browser's own zone.
    #[must_use]
    pub fn browser_timezone(self) -> Self {
        Self(self.0.prop("timezone", crate::i18n::timezone::BROWSER))
    }

    /// Shows the time relative to now, such as "3 hours ago", with the exact time as its tooltip.
    #[must_use]
    pub fn since(self) -> Self {
        Self(self.0.prop("format", "since"))
    }
}

macro_rules! editable_builder {
    ($name:ident) => {
        impl $name {
            /// Adds a rule the edited value must pass; a failure is shown as a toast and the cell goes back.
            #[must_use]
            pub fn rule(self, rule: Rule) -> Self {
                Self(self.0.with_inline(|inline, _| inline.rule(rule)))
            }

            /// Adds rules the edited value must pass.
            #[must_use]
            pub fn rules(self, rules: impl IntoIterator<Item = Rule>) -> Self {
                Self(
                    self.0
                        .with_inline(|inline, _| rules.into_iter().for_each(|rule| inline.rule(rule))),
                )
            }

            /// Does not accept an empty value.
            #[must_use]
            pub fn required(self) -> Self {
                Self(self.0.with_inline(|inline, _| inline.require()))
            }

            /// Allows the edit only when `check` resolves to true for the record, on top of the
            /// resource's [`can_update`](crate::Resource::can_update). The cell is disabled where it
            /// does not, and a request that edits it anyway gets a 403.
            #[must_use]
            pub fn authorize<M, F>(self, check: F) -> Self
            where
                M: Model,
                F: for<'a> Fn(
                        &'a laravel::http::Request,
                        &'a M,
                    ) -> crate::resource::BoxFuture<'a, laravel::Result<bool>>
                    + Send
                    + Sync
                    + 'static,
            {
                Self(self.0.authorize_edit::<M, F>(check))
            }

            /// Disables the cell of the records for which `disabled` holds, and refuses to edit them.
            #[must_use]
            pub fn disabled_when<M: Model>(self, disabled: impl Fn(&M) -> bool + Send + Sync + 'static) -> Self {
                Self(
                    self.0
                        .with_inline(|inline, name| inline.disable_when::<M>(name, disabled)),
                )
            }
        }
    };
}

/// A switch that saves a boolean column as the user flips it: the cell updates at once, and goes back with
/// a toast when the server refuses.
///
/// The edit needs the resource's [`can_update`](crate::Resource::can_update) for the record; add
/// [`authorize`](Self::authorize) or [`disabled_when`](Self::disabled_when) to narrow it.
///
/// ```ignore
/// ToggleColumn::make("featured").disabled_when(|post: &Post| post.status != "published")
/// ```
#[derive(Debug, Clone)]
pub struct ToggleColumn(Column);

column_builder!(ToggleColumn);
editable_builder!(ToggleColumn);

impl ToggleColumn {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Column::new("toggle", name).editable(Inline::new(Kind::Bool)))
    }
}

/// A checkbox that saves a boolean column as the user ticks it; see [`ToggleColumn`].
#[derive(Debug, Clone)]
pub struct CheckboxColumn(Column);

column_builder!(CheckboxColumn);
editable_builder!(CheckboxColumn);

impl CheckboxColumn {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Column::new("checkbox", name).editable(Inline::new(Kind::Bool)))
    }
}

/// A dropdown that saves the chosen option to its column; see [`ToggleColumn`]. The value must be one of
/// the options.
#[derive(Debug, Clone)]
pub struct SelectColumn(Column);

column_builder!(SelectColumn);
editable_builder!(SelectColumn);

impl SelectColumn {
    pub fn make(name: impl Into<String>) -> Self {
        Self(
            Column::new("select", name)
                .editable(Inline::new(Kind::Any))
                .prop("options", Vec::<Value>::new()),
        )
    }

    /// Static `(value, label)` options; values keep their JSON type.
    #[must_use]
    pub fn options<V: Into<Value>, L: Into<String>>(self, options: impl IntoIterator<Item = (V, L)>) -> Self {
        let choices = Choice::list(options);
        let offered: Vec<String> = choices.iter().map(|choice| text(&choice.value)).collect();
        let column = self
            .0
            .prop("options", serde_json::to_value(&choices).unwrap_or_default());
        Self(column.with_inline(|inline, _| inline.rule(Rule::one_of(offered)))).rule_nothing()
    }

    fn rule_nothing(self) -> Self {
        self
    }
}

/// A text box that saves its column when the user leaves it or presses Enter; see [`ToggleColumn`].
#[derive(Debug, Clone)]
pub struct TextInputColumn(Column);

column_builder!(TextInputColumn);
editable_builder!(TextInputColumn);

impl TextInputColumn {
    pub fn make(name: impl Into<String>) -> Self {
        Self(
            Column::new("text-input", name)
                .editable(Inline::new(Kind::Any))
                .prop("inputType", "text"),
        )
    }

    /// The HTML input type: `text`, `number`, `email`, `url`, or `tel`.
    #[must_use]
    pub fn input_type(self, input_type: impl Into<String>) -> Self {
        Self(self.0.prop("inputType", input_type.into()))
    }

    #[must_use]
    pub fn placeholder(self, placeholder: impl Into<String>) -> Self {
        Self(self.0.prop("placeholder", placeholder.into()))
    }
}

/// A column that shows an icon for the value: by [`icons`](Self::icons), or a check and a cross for a
/// [`boolean`](Self::boolean).
#[derive(Debug, Clone)]
pub struct IconColumn(Column);

column_builder!(IconColumn);

impl IconColumn {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Column::new("icon", name))
    }

    /// Maps values to names of the frontend's icon registry, such as `("draft", "pencil")`.
    #[must_use]
    pub fn icons<V: Into<String>, I: Into<String>>(self, icons: impl IntoIterator<Item = (V, I)>) -> Self {
        let icons: Map<String, Value> = icons
            .into_iter()
            .map(|(value, icon)| (value.into(), Value::String(icon.into())))
            .collect();
        Self(self.0.prop("icons", icons))
    }

    /// Maps values to `gray`, `green`, `yellow`, `red`, or `blue`.
    #[must_use]
    pub fn colors<V: Into<String>, C: Into<String>>(self, colors: impl IntoIterator<Item = (V, C)>) -> Self {
        let colors: Map<String, Value> = colors
            .into_iter()
            .map(|(value, color)| (value.into(), Value::String(color.into())))
            .collect();
        Self(self.0.prop("colors", colors))
    }

    /// Shows a green check for true and a red cross for false.
    #[must_use]
    pub fn boolean(self) -> Self {
        Self(self.0.prop("boolean", true))
    }
}

/// A column that shows the image at a URL.
#[derive(Debug, Clone)]
pub struct ImageColumn(Column);

column_builder!(ImageColumn);

impl ImageColumn {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Column::new("image", name).prop("size", 32))
    }

    /// Crops the image to a circle, as for an avatar.
    #[must_use]
    pub fn circular(self) -> Self {
        Self(self.0.prop("shape", "circle"))
    }

    /// The width and height in pixels. Defaults to 32.
    #[must_use]
    pub fn size(self, pixels: u32) -> Self {
        Self(self.0.prop("size", pixels))
    }

    /// Reads the cell as a path on `disk`, such as the one an [`ImageUpload`](crate::ImageUpload) saves, and
    /// shows the file at the disk's URL.
    #[must_use]
    pub fn disk(self, disk: impl Into<String>) -> Self {
        Self(self.0.prop("disk", disk.into()))
    }

    /// For a [`disk`](Self::disk) whose files are not public: the image loads from a temporary signed URL.
    #[must_use]
    pub fn private(self) -> Self {
        Self(self.0.prop("visibility", "private"))
    }

    /// The image shown when the row has none.
    #[must_use]
    pub fn fallback(self, url: impl Into<String>) -> Self {
        Self(self.0.prop("fallback", url.into()))
    }
}

/// A column that shows a color, such as `#1e90ff`, as a swatch with its code.
#[derive(Debug, Clone)]
pub struct ColorColumn(Column);

column_builder!(ColorColumn);

impl ColorColumn {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Column::new("color", name))
    }

    /// Adds a button that copies the color code.
    #[must_use]
    pub fn copyable(self) -> Self {
        Self(self.0.prop("copyable", true))
    }
}
