use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, RwLock};

use laravel::context::Context;
use laravel::cookie::Cookie;
use laravel::http::{Middleware, Next, Redirect, Request, Response};
use serde_json::{Map, Value, json};

use crate::panel::Panel;
use crate::panel::navigation::AdminUser;
use crate::resource::BoxFuture;

pub(crate) const COOKIE: &str = "admin_locale";
const CONTEXT_KEY: &str = "laravel_admin.locale";
const DEFAULT_KEY: &str = "laravel_admin.locale.default";
const FALLBACK: &str = "en";
const RIGHT_TO_LEFT: [&str; 10] = ["ar", "he", "fa", "ur", "ps", "sd", "ug", "yi", "dv", "ckb"];

const EMBEDDED: [(&str, &str); 3] = [
    ("en", include_str!("../../lang/en.json")),
    ("cs", include_str!("../../lang/cs.json")),
    ("ar", include_str!("../../lang/ar.json")),
];

type Catalog = Arc<HashMap<String, String>>;

struct Catalogs {
    locales: HashMap<String, Catalog>,
    default: String,
}

fn catalogs() -> &'static RwLock<Catalogs> {
    static CATALOGS: OnceLock<RwLock<Catalogs>> = OnceLock::new();
    CATALOGS.get_or_init(|| {
        let locales = EMBEDDED
            .iter()
            .map(|(code, source)| ((*code).to_owned(), Arc::new(parse(source, code))))
            .collect();
        RwLock::new(Catalogs {
            locales,
            default: FALLBACK.to_owned(),
        })
    })
}

fn english_index() -> &'static HashMap<String, Vec<String>> {
    static INDEX: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let english: BTreeMap<String, String> = parse(EMBEDDED[0].1, "en").into_iter().collect();
        let mut index: HashMap<String, Vec<String>> = HashMap::new();
        for (key, text) in english {
            index.entry(text).or_default().push(key);
        }
        index
    })
}

fn parse(source: &str, name: &str) -> HashMap<String, String> {
    let value: Value =
        serde_json::from_str(source).unwrap_or_else(|error| panic!("the `{name}` language file is not JSON: {error}"));
    let mut flat = HashMap::new();
    flatten("", &value, &mut flat);
    flat
}

fn flatten(prefix: &str, value: &Value, into: &mut HashMap<String, String>) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                let key = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                flatten(&key, value, into);
            }
        }
        Value::String(text) => {
            into.insert(prefix.to_owned(), text.clone());
        }
        _ => {}
    }
}

type Preference =
    Arc<dyn Fn(AdminUser, Arc<Request>) -> BoxFuture<'static, laravel::Result<Option<String>>> + Send + Sync>;

#[derive(Clone, Default)]
pub(crate) struct Config {
    default: Option<String>,
    available: Vec<String>,
    path: Option<PathBuf>,
    preference: Option<Preference>,
}

impl Config {
    pub(crate) fn default_locale(&self) -> String {
        self.default
            .clone()
            .or_else(|| self.available.first().cloned())
            .unwrap_or_else(|| FALLBACK.to_owned())
    }

    pub(crate) fn available(&self) -> Vec<String> {
        let mut available = self.available.clone();
        let default = self.default_locale();
        if !available.contains(&default) {
            available.push(default);
        }
        available
    }

    pub(crate) fn allows(&self, code: &str) -> bool {
        self.available().iter().any(|locale| locale == code)
    }

    fn directory(&self) -> PathBuf {
        self.path.clone().unwrap_or_else(|| PathBuf::from("lang"))
    }
}

impl Panel {
    /// The panel's default locale, such as `"cs"`. It is offered even when [`locales`](Self::locales) does
    /// not list it, in whichever order the two are called.
    #[must_use]
    pub fn locale(mut self, code: impl Into<String>) -> Self {
        self.lang.default = Some(code.into());
        self
    }

    /// Picks the locale of a signed-in user from their stored preference: `Some(code)` wins over the
    /// language cookie when it is one of the panel's locales, `None` leaves the cookie in charge. It runs
    /// once per request and only for signed-in users, and costs the panel's user lookup (shared with the page).
    ///
    /// ```ignore
    /// panel.locales(["en", "cs"]).locale_using(|user, request| async move {
    ///     Ok(Profile::locale_of(user.id).await?)
    /// })
    /// ```
    ///
    /// The language switcher only sets the cookie; save the choice yourself if it should stick.
    #[must_use]
    pub fn locale_using<F, Fut>(mut self, preference: F) -> Self
    where
        F: Fn(AdminUser, Arc<Request>) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = laravel::Result<Option<String>>> + Send + 'static,
    {
        self.lang.preference = Some(Arc::new(move |user, request| Box::pin(preference(user, request))));
        self
    }

    #[must_use]
    pub fn locales<S: Into<String>>(mut self, codes: impl IntoIterator<Item = S>) -> Self {
        self.lang.available = codes.into_iter().map(Into::into).collect();
        self
    }

    #[must_use]
    pub fn lang_path(mut self, directory: impl Into<PathBuf>) -> Self {
        self.lang.path = Some(directory.into());
        self
    }

    pub(crate) fn install_languages(&self) {
        let directory = self.lang.directory();
        let mut added: HashMap<String, HashMap<String, String>> = HashMap::new();
        if let Ok(entries) = std::fs::read_dir(&directory) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
                    continue;
                }
                let Some(code) = path.file_stem().and_then(|stem| stem.to_str()) else {
                    continue;
                };
                if let Ok(source) = std::fs::read_to_string(&path) {
                    added.insert(code.to_owned(), parse(&source, code));
                }
            }
        }
        let mut guard = catalogs().write().unwrap_or_else(|poisoned| poisoned.into_inner());
        for (code, messages) in added {
            let mut merged = guard
                .locales
                .get(&code)
                .map(|existing| (**existing).clone())
                .unwrap_or_default();
            merged.extend(messages);
            guard.locales.insert(code, Arc::new(merged));
        }
        guard.default = self.lang.default_locale();
    }

    pub(crate) fn resolve_locale(&self, request: &Request) -> String {
        request
            .cookie(&self.scoped(COOKIE))
            .filter(|code| self.lang.allows(code))
            .unwrap_or_else(|| self.lang.default_locale())
    }

    pub(crate) async fn preferred_locale(&self, request: Request) -> laravel::Result<(Request, Option<String>)> {
        let Some(preference) = self.lang.preference.clone() else {
            return Ok((request, None));
        };
        let mut request = request;
        self.attach_user(&mut request);
        let shared = Arc::new(request);
        let code = match self.current_user(&shared).await? {
            Some(user) => preference(user, Arc::clone(&shared)).await?,
            None => None,
        };
        let request = Arc::try_unwrap(shared).map_err(|_| laravel::abort(500))?;
        Ok((request, code.filter(|code| self.lang.allows(code))))
    }

    pub(crate) fn begin_locale(&self, request: &Request, preferred: Option<String>) {
        if Context::current().is_some() {
            laravel::context::add_hidden(CONTEXT_KEY, preferred.unwrap_or_else(|| self.resolve_locale(request)));
            laravel::context::add_hidden(DEFAULT_KEY, self.lang.default_locale());
            crate::i18n::timezone::begin(self.zone_name());
        }
    }

    pub(crate) fn locale_url(&self) -> String {
        format!("{}/-/locale", self.base())
    }

    pub(crate) fn locale_prop(&self) -> Value {
        let active = locale();
        let locales: Vec<Value> = self
            .lang
            .available()
            .iter()
            .map(|code| json!({ "code": code, "label": locale_name(code), "dir": direction(code) }))
            .collect();
        json!({
            "locale": active,
            "dir": direction(&active),
            "locales": locales,
            "localeUrl": self.locale_url(),
        })
    }
}

pub(crate) struct Localize {
    panel: Arc<Panel>,
}

impl Localize {
    pub(crate) fn new(panel: Arc<Panel>) -> Self {
        Self { panel }
    }
}

impl Middleware for Localize {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let (request, preferred) = self.panel.preferred_locale(request).await?;
        self.panel.begin_locale(&request, preferred);
        Ok(next.run(request).await)
    }
}

pub(crate) async fn switch(panel: &Panel, request: Request) -> laravel::Result<Response> {
    let input: Map<String, Value> = request.parse()?;
    let code = input.get("locale").and_then(Value::as_str).unwrap_or_default();
    if !panel.lang.allows(code) {
        return Err(laravel::abort(422));
    }
    Ok(Response::new(Redirect::back().with_cookie(
        Cookie::new(panel.scoped(COOKIE), code.to_owned()).forever(),
    )))
}

pub fn locale() -> String {
    if Context::current().is_none() {
        return default_locale();
    }
    laravel::context::get_hidden::<String>(CONTEXT_KEY).unwrap_or_else(default_locale)
}

fn default_locale() -> String {
    if Context::current().is_some()
        && let Some(default) = laravel::context::get_hidden::<String>(DEFAULT_KEY)
    {
        return default;
    }
    catalogs()
        .read()
        .map(|guard| guard.default.clone())
        .unwrap_or_else(|_| FALLBACK.to_owned())
}

pub fn direction(code: &str) -> &'static str {
    let language = language_of(code);
    if RIGHT_TO_LEFT.contains(&language) {
        "rtl"
    } else {
        "ltr"
    }
}

fn language_of(code: &str) -> &str {
    code.split(['-', '_']).next().unwrap_or(code)
}

pub(crate) fn locale_name(code: &str) -> String {
    if let Some(name) = lookup_in(code, "locale.name") {
        return name;
    }
    match language_of(code) {
        "en" => "English",
        "cs" => "Čeština",
        "sk" => "Slovenčina",
        "de" => "Deutsch",
        "fr" => "Français",
        "es" => "Español",
        "it" => "Italiano",
        "pt" => "Português",
        "nl" => "Nederlands",
        "pl" => "Polski",
        "ru" => "Русский",
        "uk" => "Українська",
        "tr" => "Türkçe",
        "ar" => "العربية",
        "he" => "עברית",
        "fa" => "فارسی",
        "ur" => "اردو",
        "ja" => "日本語",
        "zh" => "中文",
        "ko" => "한국어",
        "sv" => "Svenska",
        _ => code,
    }
    .to_owned()
}

fn chain(code: &str) -> Vec<String> {
    let mut chain = vec![code.to_owned()];
    let language = language_of(code);
    if language != code {
        chain.push(language.to_owned());
    }
    for fallback in [default_locale(), FALLBACK.to_owned()] {
        if !chain.contains(&fallback) {
            chain.push(fallback);
        }
    }
    chain
}

fn lookup_in(code: &str, key: &str) -> Option<String> {
    let guard = catalogs().read().ok()?;
    guard.locales.get(code)?.get(key).cloned()
}

fn lookup(code: &str, key: &str) -> Option<String> {
    let guard = catalogs().read().ok()?;
    chain(code)
        .iter()
        .find_map(|locale| guard.locales.get(locale).and_then(|catalog| catalog.get(key)))
        .cloned()
}

pub fn trans(key: &str) -> String {
    lookup(&locale(), key).unwrap_or_else(|| key.to_owned())
}

pub fn trans_with<K: AsRef<str>, V: ToString>(key: &str, params: impl IntoIterator<Item = (K, V)>) -> String {
    interpolate(&trans(key), params)
}

pub fn trans_choice(key: &str, count: u64) -> String {
    let code = locale();
    let message = lookup(&code, key).unwrap_or_else(|| key.to_owned());
    interpolate(&choose(&message, count, &code), [("count", count)])
}

fn interpolate<K: AsRef<str>, V: ToString>(text: &str, params: impl IntoIterator<Item = (K, V)>) -> String {
    let mut text = text.to_owned();
    for (name, value) in params {
        text = text.replace(&format!("{{{}}}", name.as_ref()), &value.to_string());
    }
    text
}

fn category(code: &str, count: u64) -> &'static str {
    let (n10, n100) = (count % 10, count % 100);
    match language_of(code) {
        "cs" | "sk" => match count {
            1 => "one",
            2..=4 => "few",
            _ => "other",
        },
        "ar" => match count {
            0 => "zero",
            1 => "one",
            2 => "two",
            _ if (3..=10).contains(&n100) => "few",
            _ if (11..=99).contains(&n100) => "many",
            _ => "other",
        },
        "he" => match count {
            1 => "one",
            2 => "two",
            _ => "other",
        },
        "pl" => match count {
            1 => "one",
            _ if (2..=4).contains(&n10) && !(12..=14).contains(&n100) => "few",
            _ => "many",
        },
        "ru" | "uk" => match count {
            _ if n10 == 1 && n100 != 11 => "one",
            _ if (2..=4).contains(&n10) && !(12..=14).contains(&n100) => "few",
            _ => "many",
        },
        "fr" | "pt" => {
            if count <= 1 {
                "one"
            } else {
                "other"
            }
        }
        "ja" | "zh" | "ko" => "other",
        _ => {
            if count == 1 {
                "one"
            } else {
                "other"
            }
        }
    }
}

pub(crate) fn choose(message: &str, count: u64, code: &str) -> String {
    let forms: Vec<(Option<&str>, &str)> = message
        .split('|')
        .map(|form| match form.split_once(':') {
            Some((label, text))
                if matches!(label.trim(), "zero" | "one" | "two" | "few" | "many" | "other")
                    || label.trim().strip_prefix('=').is_some_and(|n| n.parse::<u64>().is_ok()) =>
            {
                (Some(label.trim()), text)
            }
            _ => (None, form),
        })
        .collect();
    let exact = format!("={count}");
    let wanted = category(code, count);
    let named = |label: &str| forms.iter().find(|(name, _)| *name == Some(label));
    if let Some((_, text)) = named(&exact).or_else(|| named(wanted)).or_else(|| named("other")) {
        return text.trim().to_owned();
    }
    let positional: Vec<&str> = forms
        .iter()
        .filter(|(name, _)| name.is_none())
        .map(|(_, text)| *text)
        .collect();
    let index = usize::from(wanted != "one").min(positional.len().saturating_sub(1));
    positional
        .get(index)
        .map_or_else(|| message.to_owned(), |text| text.trim().to_owned())
}

pub fn label(label: &str) -> String {
    translate_text(label, &locale()).unwrap_or_else(|| label.to_owned())
}

fn translate_text(text: &str, code: &str) -> Option<String> {
    if let Some(found) = lookup(code, text) {
        return Some(found);
    }
    english_index().get(text)?.iter().find_map(|key| lookup(code, key))
}

const TEXT_KEYS: [&str; 27] = [
    "label",
    "pluralLabel",
    "placeholder",
    "helperText",
    "hint",
    "title",
    "description",
    "heading",
    "subheading",
    "submitLabel",
    "cancelLabel",
    "confirmLabel",
    "message",
    "body",
    "tooltip",
    "text",
    "emptyHeading",
    "emptyDescription",
    "emptyText",
    "onLabel",
    "offLabel",
    "group",
    "caption",
    "helpText",
    "addLabel",
    "keyLabel",
    "valueLabel",
];

const DATA_KEYS: [&str; 10] = [
    "locales",
    "rows",
    "values",
    "record",
    "records",
    "state",
    "data",
    "initialValues",
    "default",
    "i18n",
];

pub(crate) fn localize(value: &mut Value) {
    let resource = value
        .get("resource")
        .and_then(|resource| resource.get("slug"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    localize_in(value, resource.as_deref());
}

pub(crate) fn localize_in(value: &mut Value, resource: Option<&str>) {
    walk(value, &locale(), resource);
}

pub(crate) fn localized<T: serde::Serialize>(value: &T, resource: &str) -> laravel::Result<Value> {
    let mut value = serde_json::to_value(value).map_err(|error| laravel::Error::from(std::io::Error::other(error)))?;
    localize_in(&mut value, Some(resource));
    Ok(value)
}

fn walk(value: &mut Value, code: &str, resource: Option<&str>) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(|item| walk(item, code, resource)),
        Value::Object(map) => {
            automatic_label(map, code, resource);
            for (key, child) in map.iter_mut() {
                if DATA_KEYS.contains(&key.as_str()) {
                    continue;
                }
                match child {
                    Value::String(text) if TEXT_KEYS.contains(&key.as_str()) => {
                        if let Some(translated) = translate_text(text, code) {
                            *text = translated;
                        }
                    }
                    Value::Array(_) | Value::Object(_) => walk(child, code, resource),
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

fn automatic_label(map: &mut Map<String, Value>, code: &str, resource: Option<&str>) {
    let Some(label) = map.get("label").and_then(Value::as_str) else {
        return;
    };
    let name = ["name", "id", "slug"]
        .iter()
        .find_map(|key| map.get(*key).and_then(Value::as_str))
        .map(str::to_owned);
    let Some(name) = name else { return };
    let mut keys = Vec::new();
    if map.contains_key("pluralLabel") {
        keys.push(format!("resources.{name}.label"));
    } else if label == crate::support::text::humanize(&name) {
        if let Some(resource) = resource {
            keys.push(format!("resources.{resource}.fields.{name}"));
        }
        keys.push(format!("fields.{name}"));
    }
    if map.contains_key("url") && map.contains_key("id") {
        keys.push(format!("resources.{name}.plural_label"));
        keys.push(format!("pages.{name}.label"));
    }
    if let Some(found) = keys.iter().find_map(|key| lookup(code, key)) {
        map.insert("label".to_owned(), Value::String(found));
    }
    if map.contains_key("pluralLabel")
        && let Some(found) = lookup(code, &format!("resources.{name}.plural_label"))
    {
        map.insert("pluralLabel".to_owned(), Value::String(found));
    }
}

pub(crate) fn messages(code: &str) -> BTreeMap<String, String> {
    let Ok(guard) = catalogs().read() else {
        return BTreeMap::new();
    };
    let mut messages = BTreeMap::new();
    for locale in chain(code).iter().rev() {
        if let Some(catalog) = guard.locales.get(locale) {
            for (key, text) in catalog.iter().filter(|(key, _)| !key.starts_with("server.")) {
                messages.insert(key.clone(), text.clone());
            }
        }
    }
    messages
}

pub(crate) fn shared(code: &str) -> Value {
    json!({ "locale": code, "dir": direction(code), "messages": messages(code) })
}

pub(crate) fn resource_label(slug: impl AsRef<str>, fallback: String) -> String {
    lookup(&locale(), &format!("resources.{}.label", slug.as_ref())).unwrap_or(fallback)
}

pub(crate) fn resource_plural(slug: impl AsRef<str>, fallback: String) -> String {
    lookup(&locale(), &format!("resources.{}.plural_label", slug.as_ref())).unwrap_or(fallback)
}

pub(crate) fn with_label(key: &str, label: &str) -> String {
    trans_with(key, [("label", label.to_lowercase()), ("Label", label.to_owned())])
}

impl Panel {
    pub(crate) fn shell(&self, props: &mut laravel::inertia::Props) {
        let code = locale();
        props.insert(
            "i18n",
            laravel::inertia::once(async move || shared(&code)).once_as(format!("laravel-admin.i18n.{}", locale())),
        );
        if let Some(favicon) = self.favicon_url() {
            laravel::head::merge(laravel::head::Head::new().icon(laravel::head::Icon::new(favicon)));
        }
    }
}

impl Panel {
    pub(crate) fn auth_shell(&self) -> Value {
        let mut shell = json!({ "name": self.title(), "path": self.base(), "theme": self.theme_prop() });
        if let (Some(shell), Some(locale)) = (shell.as_object_mut(), self.locale_prop().as_object()) {
            shell.extend(locale.clone());
        }
        shell
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_languages_parse_and_flatten() {
        assert_eq!(lookup_in("en", "actions.edit").as_deref(), Some("Edit"));
        assert_eq!(lookup_in("cs", "actions.edit").as_deref(), Some("Upravit"));
    }

    #[test]
    fn chooses_the_plural_form_of_the_language() {
        let czech = "one:{count} položka|few:{count} položky|other:{count} položek";
        assert_eq!(choose(czech, 1, "cs"), "{count} položka");
        assert_eq!(choose(czech, 3, "cs"), "{count} položky");
        assert_eq!(choose(czech, 9, "cs"), "{count} položek");
        assert_eq!(choose("{count} item|{count} items", 1, "en"), "{count} item");
        assert_eq!(choose("{count} item|{count} items", 2, "en"), "{count} items");
        assert_eq!(choose("=0:none|one:one|other:many", 0, "en"), "none");
    }

    #[test]
    fn right_to_left_languages_have_a_direction() {
        assert_eq!(direction("ar"), "rtl");
        assert_eq!(direction("he-IL"), "rtl");
        assert_eq!(direction("cs"), "ltr");
    }

    #[test]
    fn every_embedded_language_has_the_keys_of_english_it_translates() {
        let english = parse(EMBEDDED[0].1, "en");
        let czech = parse(EMBEDDED[1].1, "cs");
        let missing: Vec<_> = english.keys().filter(|key| !czech.contains_key(*key)).collect();
        assert!(missing.is_empty(), "cs lacks {missing:?}");
    }

    fn placeholders(text: &str) -> Vec<String> {
        let mut names: Vec<String> = text
            .split('{')
            .skip(1)
            .filter_map(|rest| rest.split_once('}').map(|(name, _)| name.to_owned()))
            .collect();
        names.sort();
        names.dedup();
        names
    }

    #[test]
    fn translations_keep_the_placeholders_of_english() {
        let english = parse(EMBEDDED[0].1, "en");
        let czech = parse(EMBEDDED[1].1, "cs");
        let mismatched: Vec<_> = english
            .iter()
            .filter(|(key, text)| {
                czech
                    .get(*key)
                    .is_some_and(|other| placeholders(other) != placeholders(text))
            })
            .map(|(key, _)| key)
            .collect();
        assert!(mismatched.is_empty(), "cs changes the placeholders of {mismatched:?}");
    }
}
