# Upgrading and known limitations

The crate is at version 0.1 and the API may change between minor versions.

## Upgrading

1. Update the crate (`cargo update -p laravel-admin`) and publish its frontend packages again with `laravel admin:publish`, then run your package manager's install. The shared props and component contracts between the crate and `@laravel-admin/core` and `@laravel-admin/react` are not versioned separately, so the two always move together. The application logs a warning when it starts with published packages of another version.
2. Run `laravel migrate`. Features register their own migrations (`admin_notifications`, `admin_access_tokens`, `admin_activity`, saved views, uploads) and only when enabled, so turning on a feature later needs a migration run too. Migrations are forward-only.
3. Rebuild the frontend (`npm run build`).
4. Run your test suite; page props are the contract, so assert on them rather than on markup.
5. Run `laravel admin:skills` to update the agent skills to the new version's (see [AI agents](ai-agents.md)).

### Behaviour changes to check

- Action `destructive()` is an explicit flag (set by the built-in delete, force delete and detach actions); MCP no longer infers it from `color("red")`. Flag your own dangerous actions.
- A panel that calls both `login()` and `guest()` panics when it boots; `password_reset`, `profile`, `registration`, `login_throttle` and `login_form` may now come before `login()`, and panic at boot (not at the call) when `login()` is missing.
- Date range filters, query builder date constraints and dashboard `Period` conditions compare days in the panel's time zone when one is set, and assume a timestamp column; use `calendar_dates()`, `calendar_date(..)` or `Period::calendar_condition` for `DATE` columns. `TextColumn::date_time()` follows the panel's zone.
- `admin_table_views` gains a nullable `tenant` column (run `laravel migrate`); views saved before it belong to no tenant and do not show on a tenant's pages.
- In path tenancy the tenant registration and settings pages reject reserved slugs (`new`, `login`, ...).
- A plain `Page` without `component()` renders `admin/{Slug}` instead of `admin/FormPage`.
- Edit pages expose a `version` prop and the update route honours an optional `_version` body field (stale saves fail with `errors._version`); `get_record` returns `version` and `update_record` accepts it. Add the lang key `resource.conflict` to custom translations.
- `Panel::live()` adds live updates and presence (see [Live updates](live.md)): the shared `admin.live` prop, a `live` prop on resource index, edit and view pages, and the `LiveUpdates` publishing API. Nothing changes for panels that do not call it.
- Custom MCP tool schemas are enforced: required properties, types and `one_of` options are checked before the handler runs.

## Known limitations

### Database

- SQL generation is exercised by this crate's tests on SQLite only. PostgreSQL and MySQL paths, including `full_text_search` (`to_tsvector`, `MATCH .. AGAINST`), build the statements but are untested.
- Full-text search needs an index you create yourself (FTS5 table, GIN or FULLTEXT index); the panel does not create it.
- Soft deletes are detected by a `deleted_at` column only.
- Cursor pagination needs a stable, indexed sort column.

### Tenancy and panels

- Panels that share a user model share the session login.
- Access tokens belong to one panel and one user, and work in every tenant that user can reach.
- `TenantQueryAudit` inspects SQL text and is a safety net, not proof; it is process-global.
- The tenant registration page supports plain inputs only.

### Live updates

- Presence needs Reverb; polling only refreshes data.
- Queued imports on a panel with tenants publish no live event.
- `LiveUpdates` outside a tenant context sends nothing on a panel with tenants.

### MCP

- Export and import are not available over MCP.
- Upload fields cannot be written over MCP.
- There is no streaming endpoint (`GET` answers 405).

### Frontend

- The shell is the React package; there is no Vue frontend.
- Custom pages and components must be registered in the package's registries; there is no runtime component discovery beyond `resolveAdminPage`.

### Performance

- The dashboard runs one count per resource card on each full load.
- Exports generate in the request below `queue_above` rows (default 1000).

### Localization

- Language files are read at boot.
- Bundled languages: English, Czech and Arabic.

## Reporting a gap

When behavior disagrees with these pages, the source (`src/` of the crate) and the tests of the [playground application](https://github.com/Majkie/laravel-admin) are authoritative.
