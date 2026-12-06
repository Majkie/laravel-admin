//! Temporary uploads: the endpoint the upload fields send each file to, and the tokens that prove a file
//! came through it.
//!
//! A dropped file is stored under a random name on the `local` disk and answered with a token that is
//! encrypted with the application key. The form submits the token, never a path, and the form's own
//! validation checks the token against the field and moves the file to the field's disk and directory.

use std::time::{SystemTime, UNIX_EPOCH};

use laravel::http::{Json, Request, UploadedFile};
use laravel::storage;
use laravel::time::ToSpan;
use laravel::validation::InvalidInput;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub(crate) const ROUTE: &str = "-/uploads";
pub(crate) const PREFIX: &str = "upload:";
pub(crate) const TEMP_DISK: &str = "local";
pub(crate) const TEMP_DIRECTORY: &str = "admin-uploads/tmp";

const LIFETIME_SECONDS: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Issued {
    #[serde(default = "default_panel")]
    pub panel: String,
    pub path: String,
    pub name: String,
    pub size: u64,
    pub mime: Option<String>,
    pub extension: Option<String>,
    pub expires: u64,
}

impl Issued {
    pub fn kilobytes(&self) -> u64 {
        self.size.div_ceil(1024)
    }

    pub fn basename(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    pub fn is_expired(&self) -> bool {
        now() > self.expires
    }

    pub fn is_temporary(&self) -> bool {
        self.path.starts_with(&format!("{TEMP_DIRECTORY}/")) && !self.path.contains("..")
    }
}

fn default_panel() -> String {
    crate::access::tokens::DEFAULT_PANEL.into()
}

pub(crate) const PANEL_CONTEXT: &str = "laravel_admin.panel";

pub(crate) fn current_panel() -> String {
    if laravel::context::Context::current().is_none() {
        return default_panel();
    }
    laravel::context::get_hidden::<String>(PANEL_CONTEXT).unwrap_or_else(default_panel)
}

pub(crate) fn open(token: &str) -> Option<Issued> {
    let payload = token.strip_prefix(PREFIX)?;
    laravel::crypt::decrypt::<Issued>(payload)
        .ok()
        .filter(|issued| issued.panel == current_panel())
}

fn seal(issued: &Issued) -> laravel::Result<String> {
    Ok(format!("{PREFIX}{}", laravel::crypt::encrypt(issued)?))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Whether a file of `mime` and `extension` matches one of `patterns`: a MIME type such as `application/pdf`,
/// a family such as `image/*`, or an extension such as `.csv`. No patterns accept everything. SVG never
/// matches a family, since it can carry scripts.
pub(crate) fn accepts(patterns: &[String], mime: Option<&str>, extension: Option<&str>) -> bool {
    if patterns.is_empty() {
        return true;
    }
    patterns.iter().any(|pattern| {
        let pattern = pattern.trim().to_ascii_lowercase();
        if let Some(family) = pattern.strip_suffix("/*") {
            return mime.is_some_and(|mime| {
                let mime = mime.to_ascii_lowercase();
                mime != "image/svg+xml" && mime.split('/').next() == Some(family)
            });
        }
        if pattern.contains('/') {
            return mime.is_some_and(|mime| mime.eq_ignore_ascii_case(&pattern));
        }
        extension.is_some_and(|extension| extension.eq_ignore_ascii_case(pattern.trim_start_matches('.')))
    })
}

#[laravel::input]
#[validate(anyone)]
struct Incoming {
    #[validate(required)]
    file: UploadedFile,
    max_size: Option<u64>,
    accept: Option<String>,
}

#[laravel::input]
struct Discarded {
    token: String,
}

pub(crate) async fn receive(mut request: Request) -> laravel::Result<Json<Value>> {
    request.load_input().await?;
    let incoming: Incoming = request.validate().await?;
    let file = &incoming.file;
    let patterns: Vec<String> = incoming
        .accept
        .iter()
        .flat_map(|accept| accept.split(','))
        .map(|pattern| pattern.trim().to_owned())
        .filter(|pattern| !pattern.is_empty())
        .collect();

    let extension = file
        .extension()
        .or_else(|| file.client_extension())
        .map(str::to_ascii_lowercase)
        .filter(|extension| extension.len() <= 10 && extension.chars().all(|c| c.is_ascii_alphanumeric()));
    let mime = file.content_type().map(str::to_owned);

    let mut errors = InvalidInput::new();
    if let Some(max) = incoming.max_size
        && file.size().div_ceil(1024) > max
    {
        errors.add(
            "file",
            crate::i18n::lang::trans_with("upload.too_large", [("size", size_label(max))]),
        );
    }
    if !accepts(&patterns, mime.as_deref(), extension.as_deref()) {
        errors.add("file", crate::i18n::lang::trans("upload.type_not_accepted"));
    }
    if !errors.is_empty() {
        return Err(errors.into());
    }

    let mut name = laravel::str::random(40);
    if let Some(extension) = &extension {
        name.push('.');
        name.push_str(extension);
    }
    let path = storage::disk(TEMP_DISK)?
        .put_file_as(TEMP_DIRECTORY, file, &name)
        .await?;

    let issued = Issued {
        panel: current_panel(),
        path,
        name: file.client_name().to_owned(),
        size: file.size(),
        mime,
        extension,
        expires: now() + LIFETIME_SECONDS,
    };
    Ok(Json(json!({
        "token": seal(&issued)?,
        "name": issued.name,
        "size": issued.size,
        "type": issued.mime,
    })))
}

pub(crate) async fn discard(mut request: Request) -> laravel::Result<Json<Value>> {
    request.load_input().await?;
    let discarded: Discarded = request.parse()?;
    if let Some(issued) = open(&discarded.token).filter(Issued::is_temporary) {
        storage::disk(TEMP_DISK)?.delete(&issued.path).await?;
    }
    Ok(Json(json!({})))
}

pub(crate) fn size_label(kilobytes: u64) -> String {
    if kilobytes >= 1024 && kilobytes.is_multiple_of(1024) {
        format!("{} MB", kilobytes / 1024)
    } else if kilobytes >= 1024 {
        format!("{:.1} MB", kilobytes as f64 / 1024.0)
    } else {
        format!("{kilobytes} KB")
    }
}

pub(crate) async fn url_of(disk: &str, path: &str, public: bool) -> Option<String> {
    let disk = storage::disk(disk).ok()?;
    if public {
        disk.url(path).await.ok()
    } else {
        disk.temporary_url(path, 30.minutes()).await.ok()
    }
}

pub(crate) async fn prune() -> laravel::Result<()> {
    prune_uploads(std::time::Duration::from_secs(LIFETIME_SECONDS)).await
}

/// Deletes the temporary uploads that are older than `age`. The panel runs it hourly for a day's age.
pub async fn prune_uploads(age: std::time::Duration) -> laravel::Result<()> {
    let disk = storage::disk(TEMP_DISK)?;
    let files: Vec<String> = laravel::stream::TryStreamExt::try_collect(disk.all_files(TEMP_DIRECTORY)).await?;
    let cutoff = SystemTime::now() - age;
    for path in files {
        if disk
            .last_modified(&path)
            .await?
            .is_some_and(|modified| modified <= cutoff)
        {
            disk.delete(&path).await?;
        }
    }
    Ok(())
}
