# Tenancy

A tenant is a row of a model, such as a `Team`, that owns the panel's data. With tenancy on, every URL belongs to one tenant, everything the panel reads is limited to that tenant's rows, and everything it creates is given to it.

```rust
use laravel::http::Request;
use laravel_admin::Tenant;

impl Tenant for Team {
    fn slug_column() -> Option<&'static str> {
        Some("slug")
    }

    async fn tenants(request: &Request) -> laravel::Result<Vec<Self>> {
        match signed_in(request).await? {
            Some(user) => user.teams().get().await,
            None => Ok(Vec::new()),
        }
    }
}

panel
    .tenant::<Team>()
    .tenant_registration::<TeamResource>()
    .tenant_profile::<TeamResource>()
```

The panel is then served at `/admin/{team-slug}/posts`. A visit to the bare `/admin` redirects to the user's last or first tenant.

## The Tenant trait

| Item | Default |
| --- | --- |
| `tenants(request)` | required: the tenants the user may access; listed in the switcher |
| `can_access_tenant(request, &tenant)` | whether `tenants` lists it; override when listing is more expensive than checking one tenant. A denied tenant is a 404 as if it did not exist; checked on every request. |
| `slug_column()` | the key. Slugs must be unique and URL safe. |
| `domain_column()` | none. A column holding a custom host (`app.acme.com`). |
| `tenant_name(&self)` | the `name`, `title` or `label` attribute |
| `tenant_avatar(&self)` | none |
| `registered(request, &tenant)` | runs after the registration page created a tenant, such as to make the user a member; the user is then sent to the new tenant |
| `Tenant::current(&request)` | `Option<&Self>`: the tenant of the request, inside resource hooks, actions, policies, form closures and widgets |

The model must be `Serialize + Clone`.

## Registration and profile pages

`tenant_registration::<R>()` serves a "New team" page at `{path}/new` built from resource `R` of the tenant model (its form, input and `can_create`; not listed in the navigation). `tenant_profile::<R>()` serves a settings page at `{path}/{tenant}/profile` that edits the current tenant with the same resource and links it from the switcher. Both panic when `tenant()` was not called first. Keep the registration form to plain inputs: relationship searches and live reactions need endpoints that page does not have. In path mode the registration and settings pages reject slugs the panel uses itself (`new`, `login`, `profile`, `-`, `mcp`, ...), because such a tenant could not be reached. The list is `laravel_admin::tenancy::RESERVED_SLUGS`, with `is_reserved_slug(slug)` to reuse in your own validation or when seeding tenants; subdomain tenancy has no such limit.

## Path, subdomain and custom domain

| Mode | Configure | URL |
| --- | --- | --- |
| Path | `tenant::<T>()` | `/admin/{slug}/posts` |
| Subdomain | `tenant::<T>().tenant_domain("{tenant}.example.com")` | `acme.example.com/admin/posts` |
| Custom domain | the above, plus `domain_column()` on the tenant | `app.acme.com/admin/posts` |

`tenant_domain` panics when the pattern has no `{tenant}`. With domains the bare panel path on any other host sends the user to a tenant's address, the registration page lives there too, every URL the panel builds stays on the current tenant's host, and the switcher links to the other tenants' hosts. Share the session between hosts with the session cookie's `domain` (`.example.com`) and add custom domains to the trusted hosts.

## Ownership

Each resource declares how its rows belong to the tenant.

| Resource hook | Meaning |
| --- | --- |
| `without_tenant_scope() -> bool` | default `false`; `true` for data every tenant shares, such as countries (`Ownership::without_tenant_scope()` from `tenant_ownership`) |
| `tenant_column() -> Option<String>` | the column that holds the tenant key when it is not named after the tenant model (`team_id` for `Team`) |
| `tenant_ownership() -> Ownership` | the full form |

```rust
fn tenant_ownership() -> Ownership {
    Ownership::through::<Post>("post_id", Ownership::auto())
}
```

`Ownership::auto()` (the column named after the tenant model), `column(name)`, `through::<Parent>(column, parent_ownership)` for rows owned through a parent, `without_tenant_scope()` (not tenant data).

The ownership is looked up by the model's table, so every query of the panel on that model follows it, including the options of a relationship field of another resource. The registry is built when the panel boots: a resource whose model has no tenant column and does not say `without_tenant_scope() -> true`, or a relationship to a table nobody declares, fails the boot with a message naming the fix.

The tenant column of a directly owned model is hidden from forms and overwritten on save, but the resource's `Input` must still declare it (`pub team_id: Option<i64>`), as the playground's `PostInput` does.

### In your own code

```rust
let drafts = tenancy::query::<Post>().filter(Post::status.eq("draft")).count().await?;
let table = db::table("posts");
let table = match tenancy::table_condition("posts") {
    Some(scope) => table.filter(scope),
    None => table,
};
```

`tenancy::query::<M>()` is `M::query()` limited to the active tenant when `M`'s table is tenant data. Use it in widgets, navigation badges, actions and anywhere you query a tenant-owned model. `tenancy::table_condition(table)` is the same filter for raw table queries. Outside a tenant request both are unscoped.

## Per-tenant unique

`.unique(Post::slug)` on a form field is unique within the current tenant when the model is tenant-owned (the same slug may exist in two teams). `.unique_without_tenant_scope(Post::slug)` checks the whole table. Both ignore the record being edited and check on blur and on submit. Relationship selects offer only the current tenant's rows; `.without_tenant_scope()` is the opt-out.

## TenantQueryAudit

A test helper that fails when a query of a tenant-owned table ran without the tenant column in it:

```rust
#[laravel::test(app = path_app)]
async fn no_panel_query_touches_an_owned_table_without_the_tenant_filter(app: Application) -> laravel::Result<()> {
    TenantQueryAudit::start();

    app.get("/admin/acme/posts").acting_as(&alice).await.assert_ok();
    app.get("/admin/acme/posts/create").acting_as(&alice).await.assert_ok();

    TenantQueryAudit::assert_clean();
    Ok(())
}
```

`start()` installs a query listener once and clears the record; `reset()` clears; `violations()` returns the offending SQL. It is a text inspection of `select`, `update` and `delete` statements: lookups by the key alone are exempt, and it looks for the owning column's name anywhere in the SQL, so treat it as a safety net, not a proof. The query listener is global to the process, so keep audit tests in their own test binary.

## Gotchas

- A tenant panel is not a guest panel: tenants come from the signed-in user, so `Tenant::tenants` decides who sees what.
- Saved views and activity entries record the tenant; access tokens belong to a user and work in every tenant the user can reach.
- Custom `McpTool`s receive a `tenant` argument unless built with `without_tenant()`. See [MCP](mcp.md#tenancy).
- Notification channels include the tenant, so a user hears only the tenant they have open.
