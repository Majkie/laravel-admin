//! Rich text and Markdown editors.
//!
//! A [`RichEditor`] saves HTML, which the server sanitises to the tags its toolbar offers before the form
//! accepts it. A [`MarkdownEditor`] saves Markdown text and previews it in the browser.

use std::collections::{HashMap, HashSet};

use laravel::model::{Column, Model};
use laravel::validation::Rule;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::{Component, Field, FieldNames, FormState, field_builder};
use crate::form::condition::Condition as FormCondition;

/// A button of an editor's toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorTool {
    Bold,
    Italic,
    Underline,
    Strike,
    Link,
    Heading,
    BulletList,
    OrderedList,
    Blockquote,
    Code,
    CodeBlock,
    HorizontalRule,
    Undo,
    Redo,
}

impl EditorTool {
    pub const ALL: [Self; 14] = [
        Self::Bold,
        Self::Italic,
        Self::Underline,
        Self::Strike,
        Self::Link,
        Self::Heading,
        Self::BulletList,
        Self::OrderedList,
        Self::Blockquote,
        Self::Code,
        Self::CodeBlock,
        Self::HorizontalRule,
        Self::Undo,
        Self::Redo,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Bold => "bold",
            Self::Italic => "italic",
            Self::Underline => "underline",
            Self::Strike => "strike",
            Self::Link => "link",
            Self::Heading => "heading",
            Self::BulletList => "bulletList",
            Self::OrderedList => "orderedList",
            Self::Blockquote => "blockquote",
            Self::Code => "code",
            Self::CodeBlock => "codeBlock",
            Self::HorizontalRule => "horizontalRule",
            Self::Undo => "undo",
            Self::Redo => "redo",
        }
    }

    fn tags(self) -> &'static [&'static str] {
        match self {
            Self::Bold => &["strong", "b"],
            Self::Italic => &["em", "i"],
            Self::Underline => &["u"],
            Self::Strike => &["s", "del"],
            Self::Link => &["a"],
            Self::Heading => &["h1", "h2", "h3", "h4", "h5", "h6"],
            Self::BulletList => &["ul", "li"],
            Self::OrderedList => &["ol", "li"],
            Self::Blockquote => &["blockquote"],
            Self::Code => &["code"],
            Self::CodeBlock => &["pre", "code"],
            Self::HorizontalRule => &["hr"],
            Self::Undo | Self::Redo => &[],
        }
    }
}

fn tools_of(field: &Field) -> Vec<EditorTool> {
    match field.props.get("toolbar").and_then(Value::as_array) {
        Some(names) => EditorTool::ALL
            .into_iter()
            .filter(|tool| names.iter().any(|name| name.as_str() == Some(tool.name())))
            .collect(),
        None => EditorTool::ALL.to_vec(),
    }
}

/// Keeps the tags the `tools` offer, and nothing that can run script: no event attributes, no `javascript:`
/// links, no styles.
#[must_use]
pub fn sanitize_html(html: &str, tools: &[EditorTool]) -> String {
    let mut tags: HashSet<&str> = ["p", "br"].into_iter().collect();
    tags.extend(tools.iter().flat_map(|tool| tool.tags().iter().copied()));
    let mut attributes: HashMap<&str, HashSet<&str>> = HashMap::new();
    if tags.contains("a") {
        attributes.insert("a", ["href", "title"].into_iter().collect());
    }
    if tags.contains("code") {
        attributes.insert("code", ["class"].into_iter().collect());
    }
    ammonia::Builder::empty()
        .tags(tags)
        .tag_attributes(attributes)
        .url_schemes(["http", "https", "mailto", "tel"].into_iter().collect())
        .link_rel(Some("noopener noreferrer nofollow"))
        .clean_content_tags(["script", "style"].into_iter().collect())
        .clean(html)
        .to_string()
}

pub(super) fn is_rich_editor(field: &Field) -> bool {
    field.kind == "rich-editor"
}

pub(super) fn clean(field: &Field, value: &str) -> String {
    sanitize_html(value, &tools_of(field))
}

macro_rules! editor_builder {
    ($name:ident) => {
        impl $name {
            /// The toolbar's buttons, in the order they appear. Defaults to all of them.
            #[must_use]
            pub fn toolbar(self, tools: impl IntoIterator<Item = EditorTool>) -> Self {
                let names: Vec<&str> = tools.into_iter().map(EditorTool::name).collect();
                Self(self.0.prop("toolbar", names))
            }

            /// Hides the toolbar. The user can still type, and use the keyboard shortcuts.
            #[must_use]
            pub fn without_toolbar(self) -> Self {
                Self(self.0.prop("toolbar", Vec::<String>::new()))
            }

            /// The height of the writing area, in lines of text.
            #[must_use]
            pub fn rows(self, rows: u32) -> Self {
                Self(self.0.prop("rows", rows))
            }

            /// At most this many characters, counting the markup too.
            #[must_use]
            pub fn max_length(self, max: usize) -> Self {
                Self(self.0.prop("maxLength", max).rule(Rule::max_length(max)))
            }
        }
    };
}

/// A WYSIWYG editor that saves HTML.
///
/// The server sanitises the HTML to the tags of the [`toolbar`](Self::toolbar): a link-less toolbar saves no
/// links, whatever the browser sent.
///
/// ```ignore
/// RichEditor::make("body")
///     .toolbar([EditorTool::Bold, EditorTool::Italic, EditorTool::Link, EditorTool::BulletList])
///     .rows(10)
/// ```
#[derive(Debug, Clone)]
pub struct RichEditor(Field);

field_builder!(RichEditor);
editor_builder!(RichEditor);

impl RichEditor {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Field::new("rich-editor", name).prop("rows", 8))
    }
}

/// A Markdown editor with a toolbar and a preview tab. Saves the Markdown text as typed.
///
/// ```ignore
/// MarkdownEditor::make("notes").rows(12).toolbar([EditorTool::Bold, EditorTool::Link])
/// ```
#[derive(Debug, Clone)]
pub struct MarkdownEditor(Field);

field_builder!(MarkdownEditor);
editor_builder!(MarkdownEditor);

impl MarkdownEditor {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Field::new("markdown-editor", name).prop("rows", 10))
    }
}

impl super::Form {
    pub(super) fn sanitize_editors(&self, values: &mut serde_json::Map<String, Value>, included: &HashSet<&str>) {
        for field in self.fields.iter().filter(|field| is_rich_editor(field)) {
            if !included.contains(field.name.as_str()) {
                continue;
            }
            if let Some(Value::String(html)) = values.get(&field.name) {
                let cleaned = clean(field, html);
                values.insert(field.name.clone(), Value::String(cleaned));
            }
        }
    }
}
