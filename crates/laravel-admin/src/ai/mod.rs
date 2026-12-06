mod access;
mod anthropic;
mod chat;
mod conversation;
mod edits;
mod history;
mod message;
mod openai;
mod prompt;
mod provider;
mod records;
#[cfg(test)]
mod tests;
mod tools;
mod widgets;

use std::future::Future;
use std::sync::{Arc, LazyLock, OnceLock};

use laravel::config::Env;
use laravel::http::Request;
use serde_json::{Value, json};

use crate::panel::navigation::AdminUser;
use crate::panel::{Gate, Panel};

pub(crate) use chat::chat;
pub(crate) use history::{destroy, index, show};
pub(crate) use message::{Call, Message, ToolResult};
pub(crate) use provider::{Completion, Delta, Failure, Prompt, Stop, ToolDefinition, open};
#[cfg(test)]
pub(crate) use provider::{Reply, Usage};
pub(crate) use records::records;
pub(crate) use widgets::widget;

pub(crate) const ROUTE: &str = "-/ai";

#[derive(Debug, serde::Deserialize)]
pub(crate) struct Params {
    pub tenant: Option<String>,
    pub id: Option<String>,
    pub resource: Option<String>,
    pub widget: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiProvider {
    Anthropic,
    OpenAi,
    OpenRouter,
    Gemini,
    Groq,
    Mistral,
    DeepSeek,
    XAi,
    Ollama,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Confirm {
    #[default]
    Writes,
    Destructive,
}

impl AiProvider {
    const ALL: [Self; 9] = [
        Self::Anthropic,
        Self::OpenAi,
        Self::OpenRouter,
        Self::Gemini,
        Self::Groq,
        Self::Mistral,
        Self::DeepSeek,
        Self::XAi,
        Self::Ollama,
    ];

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::OpenAi => "openai",
            Self::OpenRouter => "openrouter",
            Self::Gemini => "gemini",
            Self::Groq => "groq",
            Self::Mistral => "mistral",
            Self::DeepSeek => "deepseek",
            Self::XAi => "xai",
            Self::Ollama => "ollama",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Anthropic => "Anthropic",
            Self::OpenAi => "OpenAI",
            Self::OpenRouter => "OpenRouter",
            Self::Gemini => "Gemini",
            Self::Groq => "Groq",
            Self::Mistral => "Mistral",
            Self::DeepSeek => "DeepSeek",
            Self::XAi => "xAI",
            Self::Ollama => "Ollama",
        }
    }

    fn key_variable(self) -> Option<&'static str> {
        match self {
            Self::Anthropic => Some("ANTHROPIC_API_KEY"),
            Self::OpenAi => Some("OPENAI_API_KEY"),
            Self::OpenRouter => Some("OPENROUTER_API_KEY"),
            Self::Gemini => Some("GEMINI_API_KEY"),
            Self::Groq => Some("GROQ_API_KEY"),
            Self::Mistral => Some("MISTRAL_API_KEY"),
            Self::DeepSeek => Some("DEEPSEEK_API_KEY"),
            Self::XAi => Some("XAI_API_KEY"),
            Self::Ollama => None,
        }
    }

    fn default_base_url(self) -> &'static str {
        match self {
            Self::Anthropic => "https://api.anthropic.com",
            Self::OpenAi => "https://api.openai.com/v1",
            Self::OpenRouter => "https://openrouter.ai/api/v1",
            Self::Gemini => "https://generativelanguage.googleapis.com/v1beta/openai",
            Self::Groq => "https://api.groq.com/openai/v1",
            Self::Mistral => "https://api.mistral.ai/v1",
            Self::DeepSeek => "https://api.deepseek.com/v1",
            Self::XAi => "https://api.x.ai/v1",
            Self::Ollama => "http://localhost:11434/v1",
        }
    }

    fn default_model(self) -> Option<&'static str> {
        match self {
            Self::Anthropic => Some("claude-opus-5-5"),
            Self::OpenAi => Some("gpt-6.1-sol"),
            Self::Gemini => Some("gemini-3.8-flash"),
            Self::Mistral => Some("mistral-large-latest"),
            Self::DeepSeek => Some("deepseek-chat"),
            Self::OpenRouter | Self::Groq | Self::XAi | Self::Ollama => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effort {
    Low,
    Medium,
    High,
    XHigh,
    Max,
}

impl Effort {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
            Self::Max => "max",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AiModel {
    id: String,
    label: Option<String>,
    description: Option<String>,
    effort: Option<Effort>,
    provider: Option<AiProvider>,
}

impl AiModel {
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: None,
            description: None,
            effort: None,
            provider: None,
        }
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    #[must_use]
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }

    #[must_use]
    pub fn effort(mut self, effort: Effort) -> Self {
        self.effort = Some(effort);
        self
    }

    #[must_use]
    pub fn provider(mut self, provider: AiProvider) -> Self {
        self.provider = Some(provider);
        self
    }

    fn key(&self) -> String {
        match self.effort {
            Some(effort) => format!("{}:{}", self.id, effort.id()),
            None => self.id.clone(),
        }
    }
}

impl From<&str> for AiModel {
    fn from(id: &str) -> Self {
        Self::new(id)
    }
}

impl From<String> for AiModel {
    fn from(id: String) -> Self {
        Self::new(id)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Resolved {
    pub models: Vec<ResolvedModel>,
    pub skipped: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct ResolvedModel {
    pub key: String,
    pub label: String,
    pub description: Option<String>,
    pub provider: AiProvider,
    pub model: String,
    pub base_url: String,
    pub api_key: Option<String>,
    pub effort: Option<Effort>,
}

impl Resolved {
    pub(crate) fn default_model(&self) -> &ResolvedModel {
        &self.models[0]
    }

    pub(crate) fn pick(&self, key: Option<&str>) -> &ResolvedModel {
        key.and_then(|key| self.models.iter().find(|model| model.key == key))
            .unwrap_or_else(|| self.default_model())
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Unavailable {
    pub reason: String,
}

#[derive(Clone)]
pub struct Ai {
    provider: Option<AiProvider>,
    models: Vec<AiModel>,
    api_key: Option<String>,
    base_url: Option<String>,
    name: String,
    instructions: Option<String>,
    suggestions: Vec<String>,
    read_only: bool,
    confirm: Confirm,
    max_steps: usize,
    rate_limit: u32,
    gate: Option<Gate>,
    resolved: Arc<OnceLock<Result<Resolved, Unavailable>>>,
}

impl Default for Ai {
    fn default() -> Self {
        Self {
            provider: None,
            models: Vec::new(),
            api_key: None,
            base_url: None,
            name: "Assistant".into(),
            instructions: None,
            suggestions: Vec::new(),
            read_only: false,
            confirm: Confirm::default(),
            max_steps: 16,
            rate_limit: 20,
            gate: None,
            resolved: Arc::default(),
        }
    }
}

impl Ai {
    #[must_use]
    pub fn provider(mut self, provider: AiProvider) -> Self {
        self.provider = Some(provider);
        self
    }

    #[must_use]
    pub fn model(mut self, model: impl Into<AiModel>) -> Self {
        self.models = vec![model.into()];
        self
    }

    #[must_use]
    pub fn models<M: Into<AiModel>>(mut self, models: impl IntoIterator<Item = M>) -> Self {
        self.models = models.into_iter().map(Into::into).collect();
        self
    }

    #[must_use]
    pub fn api_key(mut self, key: impl Into<String>) -> Self {
        self.api_key = Some(key.into());
        self
    }

    #[must_use]
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = Some(url.into());
        self
    }

    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    #[must_use]
    pub fn instructions(mut self, text: impl Into<String>) -> Self {
        self.instructions = Some(text.into());
        self
    }

    #[must_use]
    pub fn suggestions<S: Into<String>>(mut self, prompts: impl IntoIterator<Item = S>) -> Self {
        self.suggestions = prompts.into_iter().map(Into::into).collect();
        self
    }

    #[must_use]
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    #[must_use]
    pub fn confirm(mut self, confirm: Confirm) -> Self {
        self.confirm = confirm;
        self
    }

    #[must_use]
    pub fn max_steps(mut self, steps: usize) -> Self {
        self.max_steps = steps;
        self
    }

    #[must_use]
    pub fn rate_limit(mut self, per_minute: u32) -> Self {
        self.rate_limit = per_minute;
        self
    }

    #[must_use]
    pub fn visible_to<F, Fut>(mut self, allowed: F) -> Self
    where
        F: Fn(AdminUser, Arc<Request>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<bool>> + Send + 'static,
    {
        self.gate = Some(Arc::new(move |user, request| Box::pin(allowed(user, request))));
        self
    }

    fn resolve_in(&self, env: &Env) -> Result<Resolved, Unavailable> {
        let default = self.pick_provider(env)?;
        if self.models.is_empty() {
            return self.resolve_single(default, env);
        }
        let mut models: Vec<ResolvedModel> = Vec::new();
        let mut skipped = Vec::new();
        for configured in &self.models {
            let key = configured.key();
            if models.iter().any(|model| model.key == key) {
                continue;
            }
            let provider = configured.provider.unwrap_or(default);
            match self.key_for(provider, default, env) {
                Ok(api_key) => models.push(ResolvedModel {
                    label: configured.label.clone().unwrap_or_else(|| configured.id.clone()),
                    description: configured.description.clone(),
                    provider,
                    model: configured.id.clone(),
                    base_url: self.base_url_for(provider, default),
                    api_key,
                    effort: configured.effort,
                    key,
                }),
                Err(error) => skipped.push(format!("`{}`: {}", configured.id, error.reason)),
            }
        }
        if models.is_empty() {
            return Err(unavailable(skipped.join(" ")));
        }
        Ok(Resolved { models, skipped })
    }

    fn resolve_single(&self, provider: AiProvider, env: &Env) -> Result<Resolved, Unavailable> {
        let api_key = self.pick_key(provider, env)?;
        let model = filled(env, "ADMIN_AI_MODEL")
            .or_else(|| provider.default_model().map(Into::into))
            .ok_or_else(|| {
                unavailable(format!(
                    "{} has no default model: set ADMIN_AI_MODEL or call `.model(..)` on the panel's AI configuration.",
                    provider.label()
                ))
            })?;
        Ok(Resolved {
            models: vec![ResolvedModel {
                key: model.clone(),
                label: model.clone(),
                description: None,
                provider,
                model,
                base_url: self.base_url_for(provider, provider),
                api_key,
                effort: None,
            }],
            skipped: Vec::new(),
        })
    }

    fn key_for(&self, provider: AiProvider, default: AiProvider, env: &Env) -> Result<Option<String>, Unavailable> {
        if provider == default {
            return self.pick_key(provider, env);
        }
        let Some(variable) = provider.key_variable() else {
            return Ok(None);
        };
        filled(env, variable)
            .map(Some)
            .ok_or_else(|| unavailable(format!("{} needs an API key: set {variable}.", provider.label())))
    }

    fn base_url_for(&self, provider: AiProvider, default: AiProvider) -> String {
        let url = match &self.base_url {
            Some(url) if provider == default => url.as_str(),
            _ => provider.default_base_url(),
        };
        url.trim_end_matches('/').to_owned()
    }

    fn pick_provider(&self, env: &Env) -> Result<AiProvider, Unavailable> {
        if let Some(provider) = self.provider {
            return Ok(provider);
        }
        if let Some(name) = filled(env, "ADMIN_AI_PROVIDER") {
            return AiProvider::ALL
                .into_iter()
                .find(|provider| provider.id().eq_ignore_ascii_case(&name))
                .ok_or_else(|| {
                    let ids: Vec<_> = AiProvider::ALL.iter().map(|provider| provider.id()).collect();
                    unavailable(format!(
                        "ADMIN_AI_PROVIDER is `{name}`, which is not a known provider. Use one of: {}.",
                        ids.join(", ")
                    ))
                });
        }
        AiProvider::ALL
            .into_iter()
            .find(|provider| {
                provider
                    .key_variable()
                    .is_some_and(|variable| filled(env, variable).is_some())
            })
            .ok_or_else(|| {
                let variables: Vec<_> = AiProvider::ALL
                    .iter()
                    .filter_map(|provider| provider.key_variable())
                    .collect();
                unavailable(format!(
                    "No AI provider is configured: set one of {}, or set ADMIN_AI_PROVIDER=ollama for a local model.",
                    variables.join(", ")
                ))
            })
    }

    fn pick_key(&self, provider: AiProvider, env: &Env) -> Result<Option<String>, Unavailable> {
        let Some(variable) = provider.key_variable() else {
            return Ok(self.api_key.clone());
        };
        self.api_key
            .clone()
            .or_else(|| filled(env, variable))
            .map(Some)
            .ok_or_else(|| {
                unavailable(format!(
                    "{} needs an API key: set {variable} or call `.api_key(..)` on the panel's AI configuration.",
                    provider.label()
                ))
            })
    }
}

fn filled(env: &Env, variable: &str) -> Option<String> {
    env.get::<String>(variable).filter(|value| !value.trim().is_empty())
}

fn unavailable(reason: String) -> Unavailable {
    Unavailable { reason }
}

#[derive(Clone, Default)]
pub(crate) struct Config {
    ai: Option<Ai>,
    env: Option<Arc<Env>>,
}

static DISABLED: LazyLock<Unavailable> = LazyLock::new(|| unavailable("The AI assistant is not enabled.".into()));

impl Config {
    pub(crate) fn is_enabled(&self) -> bool {
        self.ai.is_some()
    }

    pub(crate) fn name(&self) -> &str {
        self.ai.as_ref().map_or("Assistant", |ai| &ai.name)
    }

    pub(crate) fn instructions(&self) -> Option<&str> {
        self.ai.as_ref()?.instructions.as_deref()
    }

    pub(crate) fn suggestions(&self) -> &[String] {
        self.ai.as_ref().map_or(&[], |ai| &ai.suggestions)
    }

    pub(crate) fn is_read_only(&self) -> bool {
        self.ai.as_ref().is_some_and(|ai| ai.read_only)
    }

    pub(crate) fn confirm(&self) -> Confirm {
        self.ai.as_ref().map_or_else(Confirm::default, |ai| ai.confirm)
    }

    pub(crate) fn max_steps(&self) -> usize {
        self.ai.as_ref().map_or(16, |ai| ai.max_steps)
    }

    pub(crate) fn rate_limit(&self) -> u32 {
        self.ai.as_ref().map_or(20, |ai| ai.rate_limit)
    }

    pub(crate) fn gate(&self) -> Option<&Gate> {
        self.ai.as_ref()?.gate.as_ref()
    }

    pub(crate) fn resolve(&self) -> Result<&Resolved, &Unavailable> {
        let Some(ai) = &self.ai else {
            return Err(&DISABLED);
        };
        ai.resolved
            .get_or_init(|| match &self.env {
                Some(env) => ai.resolve_in(env),
                None => ai.resolve_in(&Env::from_process()),
            })
            .as_ref()
    }

    pub(crate) fn use_env(&mut self, env: Arc<Env>) {
        self.env = Some(env);
    }

    pub(crate) fn warn_when_unavailable(&self) {
        if !self.is_enabled() {
            return;
        }
        match self.resolve() {
            Ok(resolved) => {
                for reason in &resolved.skipped {
                    tracing::warn!(%reason, "an AI model is skipped");
                }
            }
            Err(unavailable) => tracing::warn!(reason = %unavailable.reason, "the AI assistant is disabled"),
        }
    }
}

pub(crate) fn snapshot(env: &Env) -> Env {
    let names = ["ADMIN_AI_PROVIDER", "ADMIN_AI_MODEL"]
        .into_iter()
        .chain(AiProvider::ALL.into_iter().filter_map(AiProvider::key_variable));
    names
        .filter_map(|name| Some((name, env.get::<String>(name)?)))
        .collect()
}

pub(crate) async fn prop(panel: &Panel, user: Option<&AdminUser>, request: &Arc<Request>) -> laravel::Result<Value> {
    let (Some(user), Ok(resolved)) = (user.filter(|user| user.id.is_some()), panel.ai.resolve()) else {
        return Ok(Value::Null);
    };
    if panel.tenancy().is_some() && crate::tenancy::active_slug().is_none() {
        return Ok(Value::Null);
    }
    if let Some(gate) = panel.ai.gate()
        && !gate(user.clone(), Arc::clone(request)).await?
    {
        return Ok(Value::Null);
    }
    Ok(json!({
        "url": format!("{}/{ROUTE}", panel.prefix()),
        "name": panel.ai.name(),
        "model": resolved.default_model().key,
        "models": resolved.models.iter().map(|model| json!({
            "id": model.key,
            "label": model.label,
            "description": model.description,
        })).collect::<Vec<_>>(),
        "suggestions": panel.ai.suggestions(),
        "readOnly": panel.ai.is_read_only(),
    }))
}

impl Panel {
    #[must_use]
    pub fn ai(mut self) -> Self {
        self.ai.ai.get_or_insert_with(Ai::default);
        self
    }

    #[must_use]
    pub fn ai_with(mut self, configure: impl FnOnce(Ai) -> Ai) -> Self {
        let ai = self.ai.ai.take().unwrap_or_default();
        self.ai.ai = Some(configure(ai));
        self
    }

    pub(crate) fn has_ai(&self) -> bool {
        self.ai.is_enabled()
    }
}
