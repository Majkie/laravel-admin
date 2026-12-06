use std::sync::Arc;
use std::time::Duration;

use laravel::container::Inject;
use laravel::http::Request;
use laravel::model::{create, model, row, update};
use laravel::queue::{Queueable, job};
use laravel::storage::{self, Bytes};
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::read;
use super::{DISK, Import, Options, Outcome};
use crate::action::export::csv_chunk;
use crate::action::export::download;
use crate::notification::{Notification, NotificationAction};
use crate::panel::Panel;
use crate::panel::registry::Panels;
use crate::resource::{Place, Resource, resource_table};
use crate::support::background::Work;

const LINK_LIFETIME: Duration = Duration::from_secs(7 * 24 * 60 * 60);

#[derive(Debug, Clone, Queueable, Serialize, Deserialize)]
pub struct ImportJob {
    #[serde(default = "crate::panel::registry::default_id")]
    pub(crate) panel: String,
    pub(crate) import: i64,
    pub(crate) offset: u64,
}

#[job(name = "laravel-admin.import", tries = 1)]
impl ImportJob {
    async fn handle(self, panels: Inject<Panels>) -> laravel::Result<()> {
        let panel = panels.require(&self.panel)?;
        let run = ImportRun::find_or_fail(self.import).await?;
        crate::support::background::run(&panel, &run.resource.clone(), Work::Import(self)).await
    }
}

#[model(table = "admin_imports")]
pub(crate) struct ImportRun {
    pub id: i64,
    pub panel: String,
    pub resource: String,
    pub user_id: Option<String>,
    pub status: String,
    pub file: String,
    pub file_name: String,
    pub options: Value,
    pub total: i64,
    #[default]
    pub processed: i64,
    #[default]
    pub created: i64,
    #[default]
    pub updated: i64,
    #[default]
    pub failed: i64,
    pub failures_file: Option<String>,
    pub error: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "admin_import_failures")]
pub(crate) struct ImportFailure {
    pub id: i64,
    pub import_id: i64,
    pub row_number: i64,
    pub row: Value,
    pub error: String,
}

pub(crate) async fn start(
    panel: &str,
    resource: &str,
    user: Option<String>,
    file: &str,
    options: Options,
    total: u64,
) -> laravel::Result<i64> {
    let run = create!(ImportRun {
        panel: panel.to_owned(),
        resource: resource.to_owned(),
        user_id: user,
        status: "queued".to_owned(),
        file: file.to_owned(),
        file_name: file.rsplit('/').next().unwrap_or(file).to_owned(),
        options: serde_json::to_value(options)?,
        total: i64::try_from(total).unwrap_or(i64::MAX),
    })
    .await?;
    Ok(run.id)
}

fn import_of<R: Resource>(place: &Place) -> laravel::Result<Arc<Import>> {
    resource_table::<R>(place)
        .import_action()
        .ok_or_else(|| laravel::Error::msg("the resource has no import action"))
}

pub(crate) async fn perform<R: Resource>(panel: &Panel, place: &Place, job: ImportJob) -> laravel::Result<()> {
    let import = import_of::<R>(place)?;
    let run = ImportRun::find_or_fail(job.import).await?;
    if run.status == "completed" || run.status == "failed" {
        return Ok(());
    }
    match chunk(&import, run.clone(), &job).await {
        Ok(Some(next)) => {
            next.dispatch().await?;
            Ok(())
        }
        Ok(None) => finish(panel, ImportRun::find_or_fail(job.import).await?).await,
        Err(error) => abort(panel, run, &error).await,
    }
}

async fn chunk(import: &Import, mut run: ImportRun, job: &ImportJob) -> laravel::Result<Option<ImportJob>> {
    let bound = import.bound()?;
    let options: Options = serde_json::from_value(run.options.clone())?;
    let bytes = storage::disk(DISK)?.get(&run.file).await?;
    let offset = usize::try_from(job.offset).unwrap_or(usize::MAX);
    let sheet = read::window(
        &bytes,
        read::Kind::of(&run.file),
        offset,
        usize::try_from(bound.chunk).unwrap_or(1),
    )?;
    let (mut created, mut updated, mut failed) = (0_i64, 0_i64, 0_i64);
    let mut failures = Vec::new();
    for (index, cells) in sheet.rows.iter().enumerate() {
        let number = i64::try_from(offset + index + 2).unwrap_or(i64::MAX);
        let values = bound.values(&options.mapping, &options.headers, cells);
        let message = match bound.check(values, options.update, true).await {
            Ok(Outcome::Created) => {
                created += 1;
                continue;
            }
            Ok(Outcome::Updated) => {
                updated += 1;
                continue;
            }
            Ok(Outcome::Valid { .. }) => continue,
            Ok(Outcome::Invalid(message)) => message,
            Err(error) => error.to_string(),
        };
        failed += 1;
        failures.push(row!(ImportFailure {
            import_id: run.id,
            row_number: number,
            row: json!(cells),
            error: message,
        }));
    }
    if !failures.is_empty() {
        ImportFailure::insert(failures).await?;
    }
    let processed = run.processed + i64::try_from(sheet.rows.len()).unwrap_or(0);
    let created = run.created + created;
    let updated = run.updated + updated;
    let failed = run.failed + failed;
    let status = "running".to_owned();
    update!(run {
        status,
        processed,
        created,
        updated,
        failed
    })
    .await?;
    let next = job.offset + bound.chunk;
    Ok(
        (i64::try_from(next).unwrap_or(i64::MAX) < run.total && !sheet.rows.is_empty()).then_some(ImportJob {
            panel: job.panel.clone(),
            import: run.id,
            offset: next,
        }),
    )
}

async fn failure_file(run: &ImportRun) -> laravel::Result<String> {
    let options: Options = serde_json::from_value(run.options.clone())?;
    let mut header = options.headers.clone();
    header.extend(["Row".to_owned(), "Error".to_owned()]);
    let mut bytes = csv_chunk(Some(&header), &[])?.to_vec();
    let mut after = 0_i64;
    loop {
        let page = ImportFailure::query()
            .filter(ImportFailure::import_id.eq(run.id) & ImportFailure::id.gt(after))
            .order_by(ImportFailure::id.asc())
            .limit(500)
            .get()
            .await?;
        let Some(last) = page.last() else { break };
        after = last.id;
        let rows: Vec<Vec<Value>> = page
            .iter()
            .map(|failure| {
                let mut cells: Vec<Value> = failure.row.as_array().cloned().unwrap_or_default();
                cells.resize(options.headers.len(), Value::Null);
                cells.push(Value::from(failure.row_number));
                cells.push(Value::String(failure.error.clone()));
                cells
            })
            .collect();
        bytes.extend_from_slice(&csv_chunk(None, &rows)?);
    }
    let path = download::private_path("csv");
    storage::disk(DISK)?.put(&path, Bytes::from(bytes)).await?;
    Ok(path)
}

async fn finish(panel: &Panel, mut run: ImportRun) -> laravel::Result<()> {
    announce(panel, &run).await;
    let failures_file = if run.failed > 0 {
        Some(failure_file(&run).await?)
    } else {
        None
    };
    storage::disk(DISK)?.delete(&run.file).await?;
    let status = "completed".to_owned();
    update!(run { status, failures_file }).await?;
    let mut notification = Notification::make()
        .title(crate::i18n::lang::trans("import.finished_title"))
        .body(crate::i18n::lang::trans_with(
            "import.summary",
            [
                ("created", run.created),
                ("updated", run.updated),
                ("failed", run.failed),
            ],
        ));
    notification = if run.failed > 0 {
        notification.warning()
    } else {
        notification.success()
    };
    if let (Some(path), Some(user)) = (&run.failures_file, &run.user_id) {
        let name = format!("failed-rows-{}.csv", run.id);
        let url = download::link(panel, path, &name, Some(user.clone()), LINK_LIFETIME)?;
        notification = notification.action(NotificationAction::make("Download failed rows").url(url).mark_as_read());
    }
    notify(panel, &run, notification).await
}

async fn announce(panel: &Panel, run: &ImportRun) {
    if run.created + run.updated > 0 {
        crate::live::changed_slug(panel, &run.resource).await;
    }
}

async fn abort(panel: &Panel, mut run: ImportRun, error: &laravel::Error) -> laravel::Result<()> {
    announce(panel, &run).await;
    let status = "failed".to_owned();
    let error = Some(error.to_string());
    update!(run { status, error }).await?;
    let notification = Notification::make()
        .title("Import failed")
        .body(run.error.clone().unwrap_or_default())
        .danger();
    notify(panel, &run, notification).await
}

async fn notify(panel: &Panel, run: &ImportRun, notification: Notification) -> laravel::Result<()> {
    match &run.user_id {
        Some(user) if panel.has_database_notifications() => {
            notification.panel(panel.panel_id()).send_to_ids([user.clone()]).await
        }
        _ => Ok(()),
    }
}

pub(crate) async fn status(panel: &Panel, request: Request, id: i64) -> laravel::Result<Value> {
    let user = panel.current_user(&Arc::new(request)).await?.and_then(|user| user.id);
    let run = ImportRun::find(id).await?.ok_or_else(|| laravel::abort(404))?;
    if run.user_id != user || run.panel != panel.panel_id() {
        return Err(laravel::abort(404));
    }
    let failures = match (&run.failures_file, &run.user_id) {
        (Some(path), Some(user)) => Some(download::link(
            panel,
            path,
            &format!("failed-rows-{}.csv", run.id),
            Some(user.clone()),
            LINK_LIFETIME,
        )?),
        _ => None,
    };
    Ok(json!({
        "id": run.id,
        "status": run.status,
        "total": run.total,
        "processed": run.processed,
        "created": run.created,
        "updated": run.updated,
        "failed": run.failed,
        "failuresUrl": failures,
        "error": run.error,
    }))
}
