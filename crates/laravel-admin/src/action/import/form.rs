use std::sync::Arc;

use laravel::storage::{self, Bytes};
use serde_json::Value;

use super::read::{self, Kind};
use super::{Bound, DIRECTORY, DISK, Mapping, guessed};
use crate::form::state::FormState;
use crate::form::{FileUpload, Form, Placeholder, Select, Step, Toggle, Wizard};
use crate::uploads;

const PREVIEW_ROWS: usize = 200;
const SHOWN_ERRORS: usize = 5;

async fn open(value: &str) -> Option<(Bytes, Kind)> {
    let paths = match uploads::open(value) {
        Some(issued) => vec![issued.path.clone(), format!("{DIRECTORY}/{}", issued.basename())],
        None if value.starts_with(&format!("{DIRECTORY}/")) && !value.contains("..") => vec![value.to_owned()],
        None => return None,
    };
    let disk = storage::disk(DISK).ok()?;
    for path in paths {
        if let Ok(bytes) = disk.get(&path).await {
            return Some((bytes, Kind::of(&path)));
        }
    }
    None
}

async fn headers_of(value: &str) -> Vec<String> {
    match open(value).await {
        Some((bytes, kind)) => read::headers(&bytes, kind).unwrap_or_default(),
        None => Vec::new(),
    }
}

fn mapping_of(bound: &Bound, state: &FormState) -> Mapping {
    bound
        .columns
        .iter()
        .map(|column| (column.name.clone(), state.string(&format!("map_{}", column.name))))
        .collect()
}

async fn summary(bound: &Bound, state: &FormState) -> laravel::Result<String> {
    let Some((bytes, kind)) = open(&state.string("file")).await else {
        return Ok(crate::i18n::lang::trans("import.upload_first"));
    };
    let mapping = mapping_of(bound, state);
    let missing: Vec<&str> = bound
        .columns
        .iter()
        .filter(|column| column.required && mapping.get(&column.name).is_none_or(String::is_empty))
        .map(|column| column.label.as_str())
        .collect();
    if !missing.is_empty() {
        return Ok(crate::i18n::lang::trans_with(
            "import.map_required_first",
            [("columns", missing.join(", "))],
        ));
    }
    let total = read::count(&bytes, kind)?;
    let sheet = read::window(&bytes, kind, 0, PREVIEW_ROWS)?;
    let update = state.bool("update_existing");
    let (mut creates, mut updates, mut errors) = (0, 0, Vec::new());
    let mut invalid = 0;
    for (index, row) in sheet.rows.iter().enumerate() {
        let values = bound.values(&mapping, &sheet.headers, row);
        match bound.check(values, update, false).await? {
            super::Outcome::Valid { update: true } => updates += 1,
            super::Outcome::Valid { update: false } => creates += 1,
            super::Outcome::Invalid(message) => {
                invalid += 1;
                if errors.len() < SHOWN_ERRORS {
                    errors.push(crate::i18n::lang::trans_with(
                        "import.row_error",
                        [("row", (index + 2).to_string()), ("message", message.to_string())],
                    ));
                }
            }
            _ => {}
        }
    }
    let checked = sheet.rows.len();
    let mut lines = vec![crate::i18n::lang::trans_with(
        "import.rows_found",
        [
            ("total", total.to_string()),
            ("ready", (creates + updates).to_string()),
            ("checked", checked.to_string()),
            ("creates", creates.to_string()),
            ("updates", updates.to_string()),
            ("invalid", invalid.to_string()),
        ],
    )];
    if checked as u64 > 0 && total > checked as u64 {
        lines.push(crate::i18n::lang::trans_with(
            "import.only_first_checked",
            [("checked", checked)],
        ));
    }
    lines.extend(errors);
    if invalid > 0 {
        lines.push(crate::i18n::lang::trans("import.errors_skipped"));
    }
    Ok(lines.join("\n"))
}

pub(super) fn wizard(bound: &Arc<Bound>) -> Form {
    let guessing = Arc::clone(bound);
    let mut upload = Step::make("Upload")
        .description("A CSV or XLSX file with a header row")
        .field(
            FileUpload::make("file")
                .label("File")
                .required()
                .private()
                .directory(DIRECTORY)
                .accepted_types([".csv", ".xlsx"])
                .max_size(20 * 1024)
                .after_state_updated(move |state| {
                    let bound = Arc::clone(&guessing);
                    async move {
                        let headers = headers_of(&state.string("file")).await;
                        for (column, header) in guessed(&bound, &headers) {
                            state.set(&format!("map_{column}"), header);
                        }
                        Ok(())
                    }
                }),
        );
    if let Some(key) = &bound.update_by {
        upload = upload.field(
            Toggle::make("update_existing")
                .label(crate::i18n::lang::trans_with("import.update_existing", [("key", key)]))
                .default(true),
        );
    }
    let mut mapping = Step::make("Map columns").description("Match each field to a column of your file");
    let mut watched = vec!["file".to_owned(), "update_existing".to_owned()];
    for column in &bound.columns {
        let name = format!("map_{}", column.name);
        watched.push(name.clone());
        let mut select = Select::make(name)
            .label(column.label.clone())
            .placeholder("Do not import")
            .reacts_to("file")
            .options_using(|state| async move {
                let headers = headers_of(&state.string("file")).await;
                Ok(headers
                    .into_iter()
                    .map(|header| (Value::String(header.clone()), header))
                    .collect::<Vec<_>>())
            });
        if column.required {
            select = select.required();
        }
        if let Some(example) = &column.example {
            select = select.helper_text(crate::i18n::lang::trans_with("import.example", [("example", example)]));
        }
        mapping = mapping.field(select);
    }
    let reviewing = Arc::clone(bound);
    let review = Step::make("Review")
        .description("Every row is checked with the same rules as the create form")
        .field(
            Placeholder::make("review")
                .label("Summary")
                .reacts_to(watched)
                .content_using(move |state| {
                    let bound = Arc::clone(&reviewing);
                    async move { summary(&bound, &state).await }
                }),
        );
    Form::make().field(Wizard::make([upload, mapping, review]))
}
