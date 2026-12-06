//! File and image uploads.
//!
//! The browser sends each dropped file to the panel as a temporary upload and the form submits the token it
//! got back. Validation checks the token against the field's limits and moves the file to the field's disk
//! and directory, so the saved value is the file's path on that disk (a list of paths when
//! [`multiple`](FileUpload::multiple)). Paths that were not uploaded through the panel are rejected, except
//! the ones the edited record already holds.

use std::collections::HashSet;

use laravel::model::{Column, Model};
use laravel::storage;
use laravel::validation::{InvalidInput, Rule};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use super::{Component, Field, FieldNames, Form, FormState, blank, field_builder};
use crate::form::condition::Condition as FormCondition;
use crate::uploads::{self, Issued, TEMP_DISK};

const DEFAULT_DIRECTORY: &str = "uploads";

/// Where an uploaded file can be fetched from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Public,
    Private,
}

impl Visibility {
    fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Private => "private",
        }
    }

    pub(crate) fn default_disk(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Private => "local",
        }
    }
}

macro_rules! upload_builder {
    ($name:ident) => {
        impl $name {
            /// The disk the files are stored on. Without it, the disk follows the
            /// [`visibility`](Self::visibility): `public` or `local`.
            #[must_use]
            pub fn disk(self, disk: impl Into<String>) -> Self {
                Self(self.0.prop("disk", disk.into()))
            }

            /// The directory of the disk the files are stored in. Defaults to `uploads`.
            #[must_use]
            pub fn directory(self, directory: impl Into<String>) -> Self {
                Self(self.0.prop("directory", directory.into()))
            }

            /// Whether the files are served publicly or only through signed URLs. Picks the disk when none is
            /// given: `public` for a public field, `local` for a private one.
            #[must_use]
            pub fn visibility(self, visibility: Visibility) -> Self {
                Self(self.0.prop("visibility", visibility.as_str()))
            }

            /// Shorthand for [`visibility(Visibility::Public)`](Self::visibility).
            #[must_use]
            pub fn public(self) -> Self {
                self.visibility(Visibility::Public)
            }

            /// Shorthand for [`visibility(Visibility::Private)`](Self::visibility).
            #[must_use]
            pub fn private(self) -> Self {
                self.visibility(Visibility::Private)
            }

            /// Accepts several files and saves a list of paths.
            #[must_use]
            pub fn multiple(self) -> Self {
                Self(self.0.prop("multiple", true).default(json!([])))
            }

            /// The largest file allowed, in kilobytes. Checked when the file is dropped and again on save.
            #[must_use]
            pub fn max_size(self, kilobytes: u64) -> Self {
                Self(self.0.prop("maxSize", kilobytes))
            }

            /// The smallest file allowed, in kilobytes.
            #[must_use]
            pub fn min_size(self, kilobytes: u64) -> Self {
                Self(self.0.prop("minSize", kilobytes))
            }

            /// The types allowed: MIME types (`application/pdf`), families (`image/*`) and extensions
            /// (`.csv`). The server checks the file's contents, not the name the browser gave it.
            #[must_use]
            pub fn accepted_types<S: Into<String>>(self, types: impl IntoIterator<Item = S>) -> Self {
                let types: Vec<String> = types.into_iter().map(Into::into).collect();
                Self(self.0.prop("acceptedTypes", types))
            }

            /// The most files a [`multiple`](Self::multiple) field holds.
            #[must_use]
            pub fn max_files(self, max: usize) -> Self {
                Self(self.0.prop("maxFiles", max).rule(Rule::max_items(max)))
            }

            /// The fewest files a [`multiple`](Self::multiple) field holds.
            #[must_use]
            pub fn min_files(self, min: usize) -> Self {
                Self(self.0.prop("minFiles", min).rule(Rule::min_items(min)))
            }

            /// Lets the user drag the files of a [`multiple`](Self::multiple) field into another order.
            #[must_use]
            pub fn reorderable(self) -> Self {
                Self(self.0.prop("reorderable", true))
            }

            /// Leaves a saved file on its disk after it is removed from the field or its record is deleted. By
            /// default the panel deletes it.
            #[must_use]
            pub fn keep_removed_files(self) -> Self {
                Self(self.0.prop("keepRemovedFiles", true))
            }

            /// Shows thumbnails of images. On by default for [`ImageUpload`].
            #[must_use]
            pub fn image_preview(self, show: bool) -> Self {
                Self(self.0.prop("imagePreview", show))
            }
        }
    };
}

/// A field that uploads files, such as documents. Saves the path of the file, or a list of paths.
///
/// ```ignore
/// FileUpload::make("attachments")
///     .multiple()
///     .max_files(5)
///     .max_size(5 * 1024)
///     .accepted_types(["application/pdf", ".docx"])
///     .directory("posts/attachments")
/// ```
#[derive(Debug, Clone)]
pub struct FileUpload(Field);

field_builder!(FileUpload);
upload_builder!(FileUpload);

impl FileUpload {
    /// Files are private by default: stored on the `local` disk.
    pub fn make(name: impl Into<String>) -> Self {
        Self(
            Field::new("file-upload", name)
                .prop("visibility", Visibility::Private.as_str())
                .prop("imagePreview", false),
        )
    }
}

/// A [`FileUpload`] for pictures: accepts images (never SVG), shows thumbnails, and is public by default.
///
/// ```ignore
/// ImageUpload::make("cover").max_size(2048).directory("posts/covers")
/// ```
#[derive(Debug, Clone)]
pub struct ImageUpload(Field);

field_builder!(ImageUpload);
upload_builder!(ImageUpload);

impl ImageUpload {
    pub fn make(name: impl Into<String>) -> Self {
        Self(
            Field::new("image-upload", name)
                .prop("visibility", Visibility::Public.as_str())
                .prop("imagePreview", true)
                .prop("acceptedTypes", vec!["image/*"]),
        )
    }
}

pub(super) fn is_upload(field: &Field) -> bool {
    matches!(field.kind.as_str(), "file-upload" | "image-upload")
}

struct Config {
    disk: String,
    directory: String,
    accepted: Vec<String>,
    max_kilobytes: Option<u64>,
    min_kilobytes: Option<u64>,
    max_files: Option<usize>,
    multiple: bool,
    public: bool,
    keep: bool,
}

impl Config {
    fn of(field: &Field) -> Self {
        let props = &field.props;
        let public = props.get("visibility").and_then(Value::as_str) != Some("private");
        let visibility = if public {
            Visibility::Public
        } else {
            Visibility::Private
        };
        Self {
            disk: props
                .get("disk")
                .and_then(Value::as_str)
                .unwrap_or(visibility.default_disk())
                .to_owned(),
            directory: props
                .get("directory")
                .and_then(Value::as_str)
                .unwrap_or(DEFAULT_DIRECTORY)
                .trim_matches('/')
                .to_owned(),
            accepted: props
                .get("acceptedTypes")
                .and_then(Value::as_array)
                .map(|types| types.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                .unwrap_or_default(),
            max_kilobytes: props.get("maxSize").and_then(Value::as_u64),
            min_kilobytes: props.get("minSize").and_then(Value::as_u64),
            max_files: props
                .get("maxFiles")
                .and_then(Value::as_u64)
                .and_then(|max| usize::try_from(max).ok()),
            multiple: props.get("multiple") == Some(&Value::Bool(true)),
            public,
            keep: props.get("keepRemovedFiles") == Some(&Value::Bool(true)),
        }
    }

    fn join(&self, name: &str) -> String {
        if self.directory.is_empty() {
            name.to_owned()
        } else {
            format!("{}/{name}", self.directory)
        }
    }

    fn owns(&self, path: &str) -> bool {
        let inside = if self.directory.is_empty() {
            !path.is_empty()
        } else {
            path.starts_with(&format!("{}/", self.directory))
        };
        inside && !path.contains("..") && !path.contains('\\') && !path.starts_with('/')
    }
}

pub(super) enum Pending {
    Move { disk: String, from: String, to: String },
    Delete { disk: String, path: String },
}

pub(super) async fn commit(pending: Vec<Pending>) -> laravel::Result<()> {
    if pending.is_empty() {
        return Ok(());
    }
    let temporary = storage::disk(TEMP_DISK)?;
    for file in &pending {
        let Pending::Move { disk, from, to } = file else {
            continue;
        };
        let destination = storage::disk(disk)?;
        if let Err(error) = temporary.move_to_disk_as(&destination, from, to).await {
            if error.is::<storage::NotFound>() {
                let mut invalid = InvalidInput::new();
                invalid.add("file", crate::i18n::lang::trans("validation.upload_expired"));
                return Err(invalid.into());
            }
            return Err(error);
        }
    }
    for file in pending {
        if let Pending::Delete { disk, path } = file {
            storage::disk(&disk)?.delete(&path).await?;
        }
    }
    Ok(())
}

impl Form {
    pub(super) async fn check_uploads(
        &self,
        values: &mut Map<String, Value>,
        errors: &mut InvalidInput,
        state: Option<&FormState>,
        included: &HashSet<&str>,
        pending: &mut Vec<Pending>,
    ) -> laravel::Result<()> {
        for field in self.fields.iter().filter(|field| is_upload(field)) {
            if !included.contains(field.name.as_str()) || errors.errors().contains_key(&field.name) {
                continue;
            }
            let Some(value) = values.get(&field.name) else {
                continue;
            };
            let config = Config::of(field);
            let listed = if blank(value) {
                Some(Vec::new())
            } else {
                entries(value, config.multiple)
            };
            let Some(entries) = listed else {
                errors.add(
                    &field.name,
                    crate::i18n::lang::trans_with(
                        "validation.invalid",
                        [("label", crate::i18n::lang::label(&field.label))],
                    ),
                );
                continue;
            };
            let stored = state
                .and_then(FormState::record_values)
                .and_then(|record| record.get(&field.name))
                .and_then(entries_of)
                .unwrap_or_default();

            let mut accepted = Vec::with_capacity(entries.len());
            let mut failed = false;
            for entry in &entries {
                match admit(entry, &config, &stored, state.is_none(), &field.label).await? {
                    Ok((path, file)) => {
                        accepted.push(Value::String(path));
                        pending.extend(file);
                    }
                    Err(message) => {
                        errors.add(&field.name, message);
                        failed = true;
                    }
                }
            }
            if failed {
                continue;
            }
            if let Some(max) = config.max_files
                && accepted.len() > max
            {
                errors.add(
                    &field.name,
                    crate::i18n::lang::trans_with(
                        "validation.max_files",
                        [
                            ("label", crate::i18n::lang::label(&field.label)),
                            ("max", max.to_string()),
                        ],
                    ),
                );
                continue;
            }
            if !config.keep {
                for path in stored.iter().filter(|path| config.owns(path)) {
                    if !accepted.iter().any(|kept| kept.as_str() == Some(path.as_str())) {
                        pending.push(Pending::Delete {
                            disk: config.disk.clone(),
                            path: path.clone(),
                        });
                    }
                }
            }
            let value = if config.multiple {
                Value::Array(accepted)
            } else {
                accepted.into_iter().next().unwrap_or(Value::Null)
            };
            values.insert(field.name.clone(), value);
        }
        Ok(())
    }

    pub(super) async fn preview_uploads(&mut self, values: &Map<String, Value>) {
        for field in self.fields.iter_mut().filter(|field| is_upload(field)) {
            let Some(paths) = values.get(&field.name).and_then(entries_of) else {
                continue;
            };
            let config = Config::of(field);
            let mut files = Vec::with_capacity(paths.len());
            for path in paths {
                if uploads::open(&path).is_some() {
                    continue;
                }
                files.push(json!({
                    "path": path,
                    "name": path.rsplit('/').next().unwrap_or(&path),
                    "url": uploads::url_of(&config.disk, &path, config.public).await,
                }));
            }
            field.props.insert("files".into(), Value::Array(files));
        }
    }
}

fn entries(value: &Value, multiple: bool) -> Option<Vec<String>> {
    match value {
        Value::String(path) if !multiple => Some(vec![path.clone()]),
        Value::Array(_) if multiple => entries_of(value),
        _ => None,
    }
}

fn entries_of(value: &Value) -> Option<Vec<String>> {
    match value {
        Value::String(path) => Some(vec![path.clone()]),
        Value::Array(items) => items.iter().map(|item| item.as_str().map(str::to_owned)).collect(),
        _ => None,
    }
}

async fn admit(
    entry: &str,
    config: &Config,
    stored: &[String],
    standalone: bool,
    label: &str,
) -> laravel::Result<Result<(String, Option<Pending>), String>> {
    if entry.starts_with(uploads::PREFIX) {
        let admitted = token(entry, config, label);
        if admitted.is_err()
            && let Some(issued) = uploads::open(entry).filter(Issued::is_temporary)
        {
            storage::disk(TEMP_DISK)?.delete(&issued.path).await?;
        }
        return Ok(admitted);
    }
    let known = stored.iter().any(|path| path == entry);
    let existing = standalone && config.owns(entry) && storage::disk(&config.disk)?.exists(entry).await?;
    if known || existing {
        return Ok(Ok((entry.to_owned(), None)));
    }
    Ok(Err(crate::i18n::lang::trans_with(
        "upload.error_unknown",
        [("label", label)],
    )))
}

fn token(entry: &str, config: &Config, label: &str) -> Result<(String, Option<Pending>), String> {
    let Some(issued) = uploads::open(entry).filter(Issued::is_temporary) else {
        return Err(crate::i18n::lang::trans_with(
            "upload.error_unknown",
            [("label", label)],
        ));
    };
    if issued.is_expired() {
        return Err(crate::i18n::lang::trans_with(
            "upload.error_expired",
            [("label", label)],
        ));
    }
    if let Some(max) = config.max_kilobytes
        && issued.kilobytes() > max
    {
        return Err(crate::i18n::lang::trans_with(
            "upload.error_too_large",
            [("label", label.to_owned()), ("size", uploads::size_label(max))],
        ));
    }
    if let Some(min) = config.min_kilobytes
        && issued.kilobytes() < min
    {
        return Err(crate::i18n::lang::trans_with(
            "upload.error_too_small",
            [("label", label.to_owned()), ("size", uploads::size_label(min))],
        ));
    }
    if !uploads::accepts(&config.accepted, issued.mime.as_deref(), issued.extension.as_deref()) {
        return Err(crate::i18n::lang::trans_with("upload.error_type", [("label", label)]));
    }
    let to = config.join(issued.basename());
    let file = Pending::Move {
        disk: config.disk.clone(),
        from: issued.path.clone(),
        to: to.clone(),
    };
    Ok((to, Some(file)))
}

impl Form {
    pub(crate) async fn delete_files(&self, record: &Map<String, Value>) -> laravel::Result<()> {
        for field in self.fields.iter().filter(|field| is_upload(field)) {
            let config = Config::of(field);
            if config.keep {
                continue;
            }
            let paths = record.get(&field.name).and_then(entries_of).unwrap_or_default();
            for path in paths.iter().filter(|path| config.owns(path)) {
                storage::disk(&config.disk)?.delete(path).await?;
            }
        }
        Ok(())
    }
}
