# Laravel Admin documentation

An admin panel for Laravel for Rust. Read the pages in this order, or jump to the one you need.

The pages often point at the playground: the application in the [repository](https://github.com/Majkie/laravel-admin) that uses every feature, with its resources in `src/admin/` and its feature tests in `tests/`.

## Start here

1. [Getting started](getting-started.md): installation, the service provider, your first resource, the commands, the frontend.
2. [Resources](resources.md): the `Resource` trait, navigation and authorization.
3. [Forms](forms.md): fields, layouts, validation, reactive fields, uploads, rich text.
4. [Tables](tables.md): columns, filters, search, sorting, pagination, grouping, summaries, views.
5. [Actions](actions.md): row, bulk and header actions, modals, export and import.
6. [Infolists](infolists.md): the read-only view page.
7. [Relations](relations.md): relation managers, attach and detach.

## Pages and screens

- [Pages](pages.md): custom pages and form pages.
- [Dashboard](dashboard.md): widgets, lazy widgets, filters, polling.
- [Global search](global-search.md)
- [Notifications](notifications.md): flash, database, polling and broadcast.
- [Live updates and presence](live.md): pages that refresh when records change, and who else has a record open.

## Users and data access

- [Authentication](auth.md): login, password reset, profile, registration.
- [Tenancy](tenancy.md): path, subdomain and custom-domain tenants.
- [Access tokens and activity log](access-tokens-and-activity-log.md)
- [MCP server](mcp.md): connecting Claude Code and other assistants.
- [AI assistant](ai.md): the chat sidebar inside the panel.

## Customization

- [Localization and RTL](localization-and-rtl.md)
- [Theming](theming.md)
- [Time zones](time-zones.md)
- [Multiple panels](multiple-panels.md)
- [Plugins](plugins.md)

## Quality

- [AI agents](ai-agents.md): the agent skills and how to install and update them.
- [Performance](performance.md)
- [Testing](testing.md)
- [End-to-end testing](e2e-testing.md)
- [Upgrading and known limitations](upgrading-and-known-limitations.md)
