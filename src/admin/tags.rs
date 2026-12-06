use laravel_admin::{
    ColorColumn, ColorPicker, Form, Relation, Resource, Table, TextColumn, TextInput, TextInputColumn,
};

use laravel::validation::Rule;

use super::PostResource;
use crate::models::Tag;

pub struct TagResource;

#[laravel::input(fills = Tag)]
#[validate(anyone)]
pub struct TagInput {
    pub name: String,
    pub color: Option<String>,
    pub team_id: Option<i64>,
}

impl Resource for TagResource {
    type Model = Tag;
    type Input = TagInput;

    fn navigation_group() -> Option<String> {
        Some("Content".into())
    }

    fn navigation_icon() -> Option<String> {
        Some("tags".into())
    }

    fn navigation_sort() -> i32 {
        1
    }

    fn form(form: Form) -> Form {
        form.columns(2)
            .field(TextInput::make("name").required().max_length(255))
            .field(ColorPicker::make("color").swatches(["#ef4444", "#f59e0b", "#22c55e", "#3b82f6", "#8b5cf6"]))
    }

    fn table(table: Table) -> Table {
        // A lookup table that can grow without bound: Previous and Next, no totals, and no COUNT query.
        table
            .cursor_paginate()
            .column(TextColumn::make("id").label("ID").sortable())
            .column(
                TextInputColumn::make("name")
                    .required()
                    .rule(Rule::max_length(255))
                    .sortable()
                    .searchable(),
            )
            .column(ColorColumn::make("color").copyable())
            .column(
                TextColumn::make("posts_count")
                    .label("Posts")
                    .count_related(Tag::posts)
                    .sortable(),
            )
    }

    fn relations() -> Vec<Relation> {
        vec![Relation::belongs_to_many::<PostResource, _>(Tag::posts)]
    }
}
