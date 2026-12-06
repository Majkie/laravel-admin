use laravel::http::Request;
use laravel_admin::{
    Action, Component, Form, FormPage, NumberInput, Page, Section, TextInput, Textarea, Toggle, field,
};
use serde_json::{Map, Value, json};

use crate::models::{Post, Setting};

pub struct Reports;

impl Page for Reports {
    fn slug() -> String {
        "reports".into()
    }

    fn title() -> String {
        "Reports".into()
    }

    fn component() -> String {
        "admin/Reports".into()
    }

    fn navigation_group() -> Option<String> {
        Some("Insights".into())
    }

    fn navigation_icon() -> Option<String> {
        Some("chart".into())
    }

    async fn props(_request: &Request) -> laravel::Result<Map<String, Value>> {
        let total_posts = laravel::model::__query::<Post>().count().await?;
        Ok(json!({ "totalPosts": total_posts })
            .as_object()
            .cloned()
            .unwrap_or_default())
    }
}

/// A sub-page of [`Reports`], listed under it.
pub struct TrafficReport;

impl Page for TrafficReport {
    fn slug() -> String {
        "reports/traffic".into()
    }

    fn title() -> String {
        "Traffic".into()
    }

    fn component() -> String {
        "admin/Reports".into()
    }

    fn navigation_group() -> Option<String> {
        Some("Insights".into())
    }

    fn navigation_parent() -> Option<String> {
        Some("reports".into())
    }

    async fn props(request: &Request) -> laravel::Result<Map<String, Value>> {
        Reports::props(request).await
    }
}

/// A settings page, one of several under `settings/`, saved to the `settings` table.
pub struct Settings;

impl Settings {
    fn section(slug: &str, title: &str, description: &str) -> Map<String, Value> {
        json!({ "slug": slug, "description": description, "heading": title })
            .as_object()
            .cloned()
            .unwrap_or_default()
    }
}

#[laravel::input]
#[validate(anyone)]
pub struct SettingsInput {
    pub site_name: String,
    pub tagline: Option<String>,
    pub contact_email: Option<String>,
    pub posts_per_page: i64,
    pub maintenance: bool,
    pub maintenance_message: Option<String>,
}

impl Page for Settings {
    fn slug() -> String {
        "settings/general".into()
    }

    fn title() -> String {
        "General".into()
    }

    fn navigation_group() -> Option<String> {
        Some("Settings".into())
    }

    fn navigation_icon() -> Option<String> {
        Some("settings".into())
    }
}

impl FormPage for Settings {
    type Input = SettingsInput;

    fn form(form: Form) -> Form {
        form.columns(2).schema([
            Component::from(
                Section::make("Site")
                    .description("The name and defaults of the site.")
                    .columns(2)
                    .column_span_full()
                    .field(
                        TextInput::make("site_name")
                            .required()
                            .max_length(80)
                            .column_span_full(),
                    )
                    .field(
                        TextInput::make("tagline")
                            .max_length(160)
                            .character_count()
                            .column_span_full(),
                    )
                    .field(TextInput::make("contact_email").email())
                    .field(
                        NumberInput::make("posts_per_page")
                            .label("Posts per page")
                            .integer()
                            .min(1)
                            .max(100)
                            .default(15),
                    ),
            ),
            Component::from(
                Section::make("Maintenance")
                    .description("Show visitors a notice instead of the site.")
                    .column_span_full()
                    .field(Toggle::make("maintenance").on_label("Maintenance mode is on"))
                    .field(
                        Textarea::make("maintenance_message")
                            .rows(3)
                            .placeholder("We will be back shortly.")
                            .visible_when(field("maintenance").is_true())
                            .required_when(field("maintenance").is_true()),
                    ),
            ),
        ])
    }

    async fn fill(_request: &Request) -> laravel::Result<Map<String, Value>> {
        let mut values = Setting::values().await?;
        if let Some(Value::String(text)) = values.get("posts_per_page").cloned() {
            values.insert(
                "posts_per_page".into(),
                text.parse::<i64>().map_or(Value::Null, Value::from),
            );
        }
        let maintenance = values.get("maintenance").and_then(Value::as_str) == Some("1");
        values.insert("maintenance".into(), maintenance.into());
        Ok(values)
    }

    async fn save(_request: &Request, input: SettingsInput) -> laravel::Result<()> {
        Setting::put_many([
            ("site_name", Some(input.site_name)),
            ("tagline", input.tagline),
            ("contact_email", input.contact_email),
            ("posts_per_page", Some(input.posts_per_page.to_string())),
            ("maintenance", Some(u8::from(input.maintenance).to_string())),
            ("maintenance_message", input.maintenance_message),
        ])
        .await
    }

    fn description() -> Option<String> {
        Some("The name and defaults of the site.".into())
    }

    fn saved_message() -> String {
        "Settings saved.".into()
    }

    fn header_actions() -> Vec<Action> {
        vec![
            Action::make("reset")
                .label("Reset to defaults")
                .icon("refresh")
                .color("red")
                .requires_confirmation()
                .modal_description("Every saved setting is cleared.")
                .success_message("Settings reset.")
                .handle_header(|_| Setting::forget_all()),
        ]
    }
}

pub struct BillingSettings;

impl Page for BillingSettings {
    fn slug() -> String {
        "settings/billing".into()
    }

    fn title() -> String {
        "Billing".into()
    }

    fn component() -> String {
        "admin/Settings".into()
    }

    fn navigation_group() -> Option<String> {
        Some("Settings".into())
    }

    fn navigation_icon() -> Option<String> {
        Some("credit-card".into())
    }

    fn navigation_sort() -> i32 {
        1
    }

    async fn props(_request: &Request) -> laravel::Result<Map<String, Value>> {
        Ok(Settings::section(
            "billing",
            "Billing",
            "Plans, invoices, and payment methods.",
        ))
    }
}
