use laravel::container::Inject;
use laravel::model::Model;
use laravel::queue::{Queueable, job};
use laravel::storage::{self, Bytes};
use laravel::task;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::build::{Sheet, csv_chunk, fail};
use super::{ExportFormat, Run, Target, download, panel};
use crate::notification::{Notification, NotificationAction};
use crate::panel::Panel;
use crate::panel::registry::Panels;
use crate::support::background::Work;
use crate::table::Table;

#[derive(Debug, Clone, Queueable, Serialize, Deserialize)]
pub struct ExportJob {
    #[serde(default = "crate::panel::registry::default_id")]
    pub(crate) panel: String,
    pub(crate) resource: String,
    pub(crate) user: Option<String>,
    pub(crate) target: Target,
    pub(crate) format: ExportFormat,
    pub(crate) columns: Vec<String>,
    pub(crate) file_name: String,
    pub(crate) chunk: u64,
    pub(crate) lifetime_seconds: u64,
}

#[job(name = "laravel-admin.export", tries = 1)]
impl ExportJob {
    async fn handle(self, panels: Inject<Panels>) -> laravel::Result<()> {
        let panel = panels.require(&self.panel)?;
        crate::support::background::run(&panel, &self.resource.clone(), Work::Export(self)).await
    }
}

struct Generated {
    path: String,
    rows: u64,
}

async fn generate<M: Model + Serialize>(
    table: &Table,
    target: &Target,
    format: ExportFormat,
    columns: &[String],
    chunk: u64,
) -> laravel::Result<Generated> {
    let query = target.query::<M>(table).await?;
    let header = table.export_headers(columns);
    let path = download::private_path(format.extension());
    let disk = storage::disk(download::DISK)?;
    let mut rows = 0_u64;
    let mut pages = table.export_pages(query, target.sort(), columns, chunk);
    let outcome = match format {
        ExportFormat::Csv => {
            let (sender, receiver) = tokio::sync::mpsc::channel::<laravel::Result<Bytes>>(4);
            let stream = futures_util::stream::unfold(receiver, |mut receiver| async move {
                receiver.recv().await.map(|item| (item, receiver))
            });
            let producer = async {
                sender.send(Ok(csv_chunk(Some(&header), &[])?)).await.map_err(fail)?;
                while let Some(batch) = pages.next_rows().await? {
                    rows += batch.len() as u64;
                    sender.send(Ok(csv_chunk(None, &batch)?)).await.map_err(fail)?;
                }
                drop(sender);
                Ok::<_, laravel::Error>(())
            };
            task::try_join!(disk.write_stream(&path, stream), producer).map(|_| ())
        }
        ExportFormat::Xlsx => {
            let mut sheet = Sheet::new(&header)?;
            let mut written = Ok(());
            loop {
                match pages.next_rows().await {
                    Ok(Some(batch)) => {
                        rows += batch.len() as u64;
                        if let Err(error) = sheet.push(&batch) {
                            written = Err(error);
                            break;
                        }
                    }
                    Ok(None) => break,
                    Err(error) => {
                        written = Err(error);
                        break;
                    }
                }
            }
            match written {
                Ok(()) => disk.put(&path, Bytes::from(sheet.finish()?)).await,
                Err(error) => Err(error),
            }
        }
    };
    if let Err(error) = outcome {
        let _ = disk.delete(&path).await;
        return Err(error);
    }
    Ok(Generated { path, rows })
}

fn ready(rows: u64, url: String) -> Notification {
    Notification::make()
        .title(crate::i18n::lang::trans("export.ready"))
        .body(crate::i18n::lang::trans_choice("export.rows", rows))
        .success()
        .action(NotificationAction::make("Download").url(url).mark_as_read())
}

pub(crate) async fn run<M: Model + Serialize>(run: Run<'_>) -> laravel::Result<()> {
    let Run {
        table,
        config,
        cx,
        data,
        target,
    } = run;
    let (format, columns) = config.choices(&data);
    let panel = panel().await?;
    let user = cx.user().await?.and_then(|user| user.id);
    let file_name = config.download_name(table, format.extension());
    let queued = match &config.resource {
        Some(_) if user.is_some() && panel.has_database_notifications() => {
            target.query::<M>(table).await?.count().await? > config.queue_above
        }
        _ => false,
    };
    if let (true, Some(resource)) = (queued, &config.resource) {
        ExportJob {
            panel: panel.panel_id().to_owned(),
            resource: resource.clone(),
            user,
            target,
            format,
            columns,
            file_name,
            chunk: config.chunk,
            lifetime_seconds: config.lifetime.as_secs(),
        }
        .dispatch()
        .await?;
        return Notification::make()
            .title("Export started")
            .body("You will get a notification with the download link when it is ready.")
            .info()
            .send();
    }
    let generated = generate::<M>(table, &target, format, &columns, config.chunk).await?;
    let url = download::link(&panel, &generated.path, &file_name, user, config.lifetime)?;
    laravel::inertia::flash("download", Value::String(url.clone()))?;
    ready(generated.rows, url).send()
}

pub(crate) async fn perform<M: Model + Serialize>(panel: &Panel, table: &Table, job: ExportJob) -> laravel::Result<()> {
    let generated = generate::<M>(table, &job.target, job.format, &job.columns, job.chunk).await?;
    let lifetime = std::time::Duration::from_secs(job.lifetime_seconds);
    let url = download::link(panel, &generated.path, &job.file_name, job.user.clone(), lifetime)?;
    if let Some(user) = job.user.filter(|_| panel.has_database_notifications()) {
        ready(generated.rows, url)
            .panel(panel.panel_id())
            .send_to_ids([user])
            .await?;
    }
    Ok(())
}
