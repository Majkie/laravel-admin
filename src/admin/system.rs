use laravel::http::Request;
use laravel_admin::{LazyWidget, McpTool, Page, Panel, Plugin, Stat, slots};
use serde_json::{Map, Value, json};

pub struct SystemPlugin;

pub struct SystemInfo;

fn snapshot() -> Value {
    json!({
        "package": env!("CARGO_PKG_NAME"),
        "version": env!("CARGO_PKG_VERSION"),
        "environment": laravel::config().app.env.to_string(),
    })
}

impl Page for SystemInfo {
    fn slug() -> String {
        "system".into()
    }

    fn title() -> String {
        "System info".into()
    }

    fn component() -> String {
        "admin/SystemInfo".into()
    }

    fn navigation_group() -> Option<String> {
        Some("Settings".into())
    }

    fn navigation_icon() -> Option<String> {
        Some("settings".into())
    }

    async fn props(_request: &Request) -> laravel::Result<Map<String, Value>> {
        Ok(json!({ "system": snapshot() }).as_object().cloned().unwrap_or_default())
    }
}

impl Plugin for SystemPlugin {
    fn id(&self) -> &'static str {
        "system-info"
    }

    fn register(&self, panel: Panel) -> Panel {
        panel
            .page::<SystemInfo>()
            .widget(LazyWidget::make("system_version", |_, _| async {
                Ok(Stat::make("Version", env!("CARGO_PKG_VERSION")).into())
            }))
            .mcp_tool(
                McpTool::make("system_info")
                    .description("The application's package name, version and environment.")
                    .read_only()
                    .without_tenant()
                    .handler(|_, _| async { Ok(snapshot()) }),
            )
            .render_hook(slots::TOPBAR_END, "system/EnvironmentBadge")
    }
}
