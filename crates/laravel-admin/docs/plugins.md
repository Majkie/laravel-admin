# Plugins

A plugin packages resources, pages, widgets, MCP tools, frontend components and assets so several panels or applications can share them. For running several panels see [Multiple panels](multiple-panels.md).

```rust
pub struct SystemPlugin;

impl Plugin for SystemPlugin {
    fn id(&self) -> &'static str { "system-info" }

    fn register(&self, panel: Panel) -> Panel {
        panel
            .page::<SystemInfo>()
            .mcp_tool(McpTool::make("system_info").read_only().handler(|_, _| async { Ok(json!({})) }))
            .render_hook(slots::TOPBAR_END, "system/EnvironmentBadge")
            .script("/plugins/system.js")
    }
}

panel.plugin(SystemPlugin)
```

`register` runs when `panel.plugin(..)` is called and may add resources, pages, widgets, navigation items, MCP tools,
render hooks and assets. `boot(&Panel, &Container)` is async and runs once the application boots, in registration order,
after every panel is registered. `panel.has_plugin("system-info")` answers; a duplicate id panics.

Render hook slots: `slots::TOPBAR_END` (`topbar.end`), `slots::SIDEBAR_FOOTER` (`sidebar.footer`),
`slots::PAGE_HEADER_ACTIONS` (`page.header.actions`). A hook names a component key registered in the frontend `hooks`
registry and may carry props (`render_hook_with`).

## The plugin's npm package

```ts
import { columns, fields, hooks, widgets } from '@laravel-admin/react';

fields.register('color-scale', ColorScaleField);
columns.register('sparkline', SparklineColumn);
widgets.register('revenue', RevenueWidget);
hooks.register('system/EnvironmentBadge', EnvironmentBadge);

export const pages = import.meta.glob('./pages/**/*.tsx');
```

The host imports the package once (`import '@acme/admin-plugin'`) so the registrations run, and merges the package's
pages into the resolver: `resolveAdminPage(name, { ...import.meta.glob('./pages/**/*.tsx'), ...pluginPages })`, where the
keys look like `./pages/admin/SystemInfo.tsx`. Host pages win over plugin pages of the same name. `panel.script(url)` and
`panel.stylesheet(url)` load extra assets for plugins that ship a prebuilt bundle instead.

## Gotchas

- `register` runs immediately when `panel.plugin(..)` is called, so configure auth or tenancy before it if the plugin's resources depend on them.
- `boot` runs once per panel the plugin is registered on, after every panel is registered.
- A plugin's `id` is global per panel: registering the same id twice on one panel panics.
- Frontend registrations are global to the page, not per panel; use distinct keys.
