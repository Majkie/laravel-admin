use std::marker::PhantomData;
use std::time::Duration;

use laravel::auth::{Authenticatable, RequestGuard};
use laravel::http::Request;
use laravel::model::{Model, create, model};
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SCHEME: &str = "lpa_";

pub const DEFAULT_PANEL: &str = "admin";

const SECRET_LENGTH: usize = 40;

const PREFIX_LENGTH: usize = SCHEME.len() + 6;

const TOUCH_AFTER: Duration = Duration::from_secs(60);

#[model(table = "admin_access_tokens")]
pub struct AccessToken {
    pub id: i64,
    pub user_id: String,
    pub panel: String,
    pub name: String,
    pub prefix: String,
    #[serde(skip_serializing)]
    pub token_hash: String,
    pub read_only: bool,
    pub resources: Value,
    pub last_used_at: Option<Timestamp>,
    pub expires_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl AccessToken {
    #[must_use]
    pub fn issue(user_id: impl ToString, name: impl Into<String>) -> NewAccessToken {
        NewAccessToken {
            user_id: user_id.to_string(),
            panel: DEFAULT_PANEL.into(),
            name: name.into(),
            read_only: false,
            resources: Vec::new(),
            expires_at: None,
        }
    }

    #[must_use]
    pub fn can_write(&self) -> bool {
        !self.read_only
    }

    #[must_use]
    pub fn allows_resource(&self, slug: &str) -> bool {
        match &self.resources {
            Value::Array(slugs) if !slugs.is_empty() => slugs.iter().any(|allowed| allowed.as_str() == Some(slug)),
            _ => true,
        }
    }

    #[must_use]
    pub fn resource_slugs(&self) -> Vec<String> {
        match &self.resources {
            Value::Array(slugs) => slugs
                .iter()
                .filter_map(|slug| slug.as_str().map(str::to_owned))
                .collect(),
            _ => Vec::new(),
        }
    }

    #[must_use]
    pub fn is_expired(&self) -> bool {
        self.expires_at.is_some_and(|expires_at| expires_at <= now())
    }
}

#[derive(Debug, Clone)]
pub struct NewAccessToken {
    user_id: String,
    panel: String,
    name: String,
    read_only: bool,
    resources: Vec<String>,
    expires_at: Option<Timestamp>,
}

#[derive(Debug, Clone)]
pub struct IssuedToken {
    pub token: AccessToken,
    pub plain_text: String,
}

impl NewAccessToken {
    #[must_use]
    pub fn panel(mut self, panel: impl Into<String>) -> Self {
        self.panel = panel.into();
        self
    }

    #[must_use]
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    #[must_use]
    pub fn resources<S: Into<String>>(mut self, slugs: impl IntoIterator<Item = S>) -> Self {
        self.resources = slugs.into_iter().map(Into::into).collect();
        self
    }

    #[must_use]
    pub fn expires_at(mut self, expires_at: Timestamp) -> Self {
        self.expires_at = Some(expires_at);
        self
    }

    #[must_use]
    pub fn expires_in(self, lifetime: Duration) -> Self {
        let expires_at = now().checked_add(lifetime).ok();
        Self { expires_at, ..self }
    }

    pub async fn create(self) -> laravel::Result<IssuedToken> {
        let plain_text = format!("{SCHEME}{}", laravel::str::random(SECRET_LENGTH));
        let token = create!(AccessToken {
            user_id: self.user_id,
            panel: self.panel,
            name: self.name,
            prefix: plain_text.chars().take(PREFIX_LENGTH).collect::<String>(),
            token_hash: hash(&plain_text),
            read_only: self.read_only,
            resources: json!(self.resources),
            expires_at: self.expires_at,
        })
        .await?;
        Ok(IssuedToken { token, plain_text })
    }
}

pub async fn authenticate(request: &Request) -> laravel::Result<Option<AccessToken>> {
    match request.bearer_token() {
        Some(secret) => authenticate_secret(secret).await,
        None => Ok(None),
    }
}

pub async fn authenticate_for(panel: &str, request: &Request) -> laravel::Result<Option<AccessToken>> {
    Ok(authenticate(request).await?.filter(|token| token.panel == panel))
}

pub async fn authenticate_secret(secret: &str) -> laravel::Result<Option<AccessToken>> {
    if !secret.starts_with(SCHEME) {
        return Ok(None);
    }
    let Some(mut token) = AccessToken::first_where(AccessToken::token_hash.eq(hash(secret))).await? else {
        return Ok(None);
    };
    if token.is_expired() {
        return Ok(None);
    }
    let used = now();
    if token.last_used_at.is_none_or(|last| is_stale(last, used)) {
        AccessToken::query()
            .filter(AccessToken::id.eq(token.id))
            .update()
            .last_used_at(used)
            .await?;
        token.last_used_at = Some(used);
    }
    Ok(Some(token))
}

fn is_stale(last: Timestamp, used: Timestamp) -> bool {
    last.checked_add(TOUCH_AFTER).is_ok_and(|due| due <= used)
}

pub async fn authenticate_user<U: Model + Authenticatable>(
    request: &Request,
) -> laravel::Result<Option<(U, AccessToken)>> {
    let Some(token) = authenticate(request).await? else {
        return Ok(None);
    };
    Ok(owner::<U>(&token).await?.map(|user| (user, token)))
}

pub async fn owner<U: Model>(token: &AccessToken) -> laravel::Result<Option<U>> {
    let key: Result<U::Key, _> =
        serde_json::from_str(&token.user_id).or_else(|_| serde_json::from_value(Value::String(token.user_id.clone())));
    match key {
        Ok(key) => laravel::model::__query::<U>().find(key).await,
        Err(_) => Ok(None),
    }
}

pub async fn list_for(panel: &str, user_id: impl ToString) -> laravel::Result<Vec<AccessToken>> {
    AccessToken::query()
        .filter(AccessToken::user_id.eq(user_id.to_string()) & AccessToken::panel.eq(panel))
        .order_by(AccessToken::id.desc())
        .get()
        .await
}

pub async fn list(user_id: impl ToString) -> laravel::Result<Vec<AccessToken>> {
    AccessToken::query()
        .filter(AccessToken::user_id.eq(user_id.to_string()))
        .order_by(AccessToken::id.desc())
        .get()
        .await
}

pub async fn revoke(user_id: impl ToString, id: i64) -> laravel::Result<bool> {
    let deleted = AccessToken::query()
        .filter(AccessToken::user_id.eq(user_id.to_string()) & AccessToken::id.eq(id))
        .delete()
        .await?;
    Ok(deleted > 0)
}

pub struct TokenGuard<U>(PhantomData<fn() -> U>);

impl<U> TokenGuard<U> {
    #[must_use]
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<U> Default for TokenGuard<U> {
    fn default() -> Self {
        Self::new()
    }
}

impl<U: Model + Authenticatable> RequestGuard for TokenGuard<U> {
    type User = U;

    async fn user(&self, request: &Request) -> laravel::Result<Option<U>> {
        Ok(authenticate_user::<U>(request).await?.map(|(user, _)| user))
    }
}

#[must_use]
pub fn hash(secret: &str) -> String {
    hex::encode(Sha256::digest(secret.as_bytes()))
}

fn now() -> Timestamp {
    laravel::now().timestamp()
}
