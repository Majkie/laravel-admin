mod multi_panel_support;

use std::sync::{Arc, Mutex};

use laravel::testing::prelude::*;
use laravel_admin::{AdminServiceProvider, McpTool, NavigationItem, Panel, Plugin, slots};
use serde_json::json;

type Log = Arc<Mutex<Vec<String>>>;

struct Recorder {
    name: &'static str,
    log: Log,
}

impl Plugin for Recorder {
    fn id(&self) -> &'static str {
        self.name
    }

    fn register(&self, panel: Panel) -> Panel {
        self.log.lock().unwrap().push(format!("register {}", self.name));
        panel
    }

    async fn boot(&self, panel: &Panel, _app: &laravel::container::Container) -> laravel::Result<()> {
        self.log
            .lock()
            .unwrap()
            .push(format!("boot {} on {}", self.name, panel.panel_id()));
        Ok(())
    }
}

struct Toolbox;

impl Plugin for Toolbox {
    fn id(&self) -> &'static str {
        "toolbox"
    }

    fn register(&self, panel: Panel) -> Panel {
        assert!(panel.has_plugin("toolbox"));
        panel
            .navigation_item(NavigationItem::make("Toolbox docs", "https://example.com/toolbox"))
            .mcp_tool(
                McpTool::make("toolbox_ping")
                    .description("Answers pong.")
                    .read_only()
                    .without_tenant()
                    .handler(|_, _| async { Ok(json!({ "pong": true })) }),
            )
            .render_hook(slots::TOPBAR_END, "toolbox/Badge")
            .render_hook_with(slots::SIDEBAR_FOOTER, "toolbox/Footer", json!({ "text": "hi" }))
            .script("/plugins/toolbox.js")
            .stylesheet("/plugins/toolbox.css")
    }
}

struct Nested;

impl Plugin for Nested {
    fn id(&self) -> &'static str {
        "nested"
    }

    fn register(&self, panel: Panel) -> Panel {
        panel.plugin(Toolbox)
    }
}

fn recorded(log: &Log) -> Vec<String> {
    log.lock().unwrap().clone()
}

fn app_with(log: Log) -> Application {
    multi_panel_support::builder()
        .with_providers(move |providers| {
            let (first, second) = (Arc::clone(&log), Arc::clone(&log));
            providers.add(
                AdminServiceProvider::new(move |panel| {
                    multi_panel_support::user_loader(panel)
                        .path("/admin")
                        .plugin(Recorder {
                            name: "alpha",
                            log: Arc::clone(&first),
                        })
                        .plugin(Recorder {
                            name: "beta",
                            log: Arc::clone(&first),
                        })
                        .plugin(Toolbox)
                        .access_tokens()
                        .mcp_user::<app::models::User>()
                })
                .panel(move |panel| {
                    multi_panel_support::user_loader(panel)
                        .id("app")
                        .path("/app")
                        .plugin(Recorder {
                            name: "alpha",
                            log: Arc::clone(&second),
                        })
                }),
            );
        })
        .create()
}

#[laravel::test(app = with_log)]
async fn plugins_register_in_order_then_boot_in_order_per_panel(_app: Application) {
    let log = LOG.with(Clone::clone);
    assert_eq!(
        recorded(&log),
        [
            "register alpha",
            "register beta",
            "register alpha",
            "boot alpha on admin",
            "boot beta on admin",
            "boot alpha on app",
        ]
    );
}

thread_local! {
    static LOG: Log = Log::default();
}

fn with_log() -> Application {
    app_with(LOG.with(Clone::clone))
}

#[laravel::test(app = with_log)]
async fn a_plugin_extends_its_panel_only(app: Application) {
    let admin = app.get("/admin").await;
    let admin = admin.assert_inertia();
    admin
        .equals("admin.extensions.plugins", json!(["alpha", "beta", "toolbox"]))
        .equals(
            "admin.extensions.hooks",
            json!({
                "topbar.end": [{ "component": "toolbox/Badge", "props": null }],
                "sidebar.footer": [{ "component": "toolbox/Footer", "props": { "text": "hi" } }],
            }),
        )
        .equals("admin.extensions.assets.scripts", json!(["/plugins/toolbox.js"]))
        .equals("admin.extensions.assets.styles", json!(["/plugins/toolbox.css"]));
    assert!(
        admin
            .prop("admin.navigation")
            .unwrap()
            .to_string()
            .contains("Toolbox docs")
    );

    let portal = app.get("/app").await;
    let portal = portal.assert_inertia();
    portal
        .equals("admin.extensions.plugins", json!(["alpha"]))
        .equals("admin.extensions.hooks", json!({}));
    assert!(
        !portal
            .prop("admin.navigation")
            .unwrap()
            .to_string()
            .contains("Toolbox docs")
    );
}

#[laravel::test(app = with_log)]
async fn a_plugin_adds_an_mcp_tool(app: Application) -> laravel::Result<()> {
    let user = app::models::User::factory().create().await?;
    let secret = laravel_admin::tokens::AccessToken::issue(user.id, "Claude")
        .create()
        .await?
        .plain_text;
    let reply = app
        .post("/admin/mcp")
        .header("Authorization", format!("Bearer {secret}"))
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .await
        .assert_ok()
        .json();
    assert!(reply.to_string().contains("toolbox_ping"), "{reply}");
    Ok(())
}

#[test]
fn has_plugin_follows_registration_and_nested_plugins_register_their_own() {
    let panel = Panel::default().plugin(Nested);
    assert!(panel.has_plugin("nested"));
    assert!(panel.has_plugin("toolbox"));
    assert!(!panel.has_plugin("alpha"));
}

#[test]
#[should_panic(expected = "already has the plugin `toolbox`")]
fn a_duplicate_plugin_id_panics() {
    let _ = Panel::default().plugin(Toolbox).plugin(Toolbox);
}

#[test]
#[should_panic(expected = "already has the plugin `toolbox`")]
fn a_nested_duplicate_plugin_id_panics() {
    let _ = Panel::default().plugin(Toolbox).plugin(Nested);
}
