---
name: admin-auth-and-tenancy
description: Secures Laravel Admin panels and scopes them to tenants: login modes, the Account trait, built-in auth pages, resource, page and action authorization with policies, the Tenant trait, tenant ownership, and tenant-aware queries. Use when configuring who may reach a panel, restricting what a user may see or do in it, or adding or debugging multi-tenancy.
---

# Admin Authentication, Authorization & Tenancy

Consult `<admin-docs>/auth.md`, `<admin-docs>/resources.md#authorization-hooks`, and `<admin-docs>/tenancy.md` (locate via `.agents/skills/building-admin-panels/scripts/docs-path.sh`). Policies, guards, and the user model are the framework's—see the `auth-and-authorization` skill.

## Authentication: Who Reaches the Panel

| Mode | Configure | Use for |
| --- | --- | --- |
| Built-in pages | `panel.login::<User>()` | Most panels. Add `.password_reset()`, `.profile()`, `.registration()`, `.login_throttle(n)`. |
| The app's own login | nothing | Apps that already have auth pages; the panel sits behind the framework's `Authenticate` middleware. |
| Open | `panel.guest()` | Tests and demos only. |

- `login::<U>()` needs `impl laravel_admin::Account for User` (`name`, `email`, `update_profile`, `email_taken`, and `register` when registration is on), and the model registered with the session guard: `auth.session::<model::Users<User>>()`. Keep the impl in the user's model file.
- `guest()` together with `login()` panics at boot. So does `password_reset`, `profile`, or `registration` without `login`.
- Without `login`, tell the panel who the user is so the sidebar, inbox, and saved views work:

```rust
panel.user(|request| async move {
    let user: Option<User> = request.user().await?;
    Ok(user.map(|user| AdminUser::new(user.name).email(user.email).id(user.id)))
})
```

- Password-reset mail is queued through the application's mailer—it needs a queue worker.
- Registration creates users with whatever `Account::register` does; add any approval step there.

## Authorization: What a User May Do

Reaching the panel is not permission to use it. **Every hook defaults to `true` and no policy is resolved for you**, so a new resource is fully open to every panel user until you say otherwise. Wire each resource to its policy:

```rust
impl Resource for PostResource {
    async fn can_view_any(request: &Request) -> laravel::Result<bool> {
        request.can(PostPolicy::view_any, ()).await
    }

    async fn can_create(request: &Request) -> laravel::Result<bool> {
        request.can(PostPolicy::create, ()).await
    }

    async fn can_update(request: &Request, post: &Post) -> laravel::Result<bool> {
        request.can(PostPolicy::update, post).await
    }

    async fn can_delete(request: &Request, post: &Post) -> laravel::Result<bool> {
        request.can(PostPolicy::delete, post).await
    }
}
```

| Surface | Guard |
| --- | --- |
| Resource pages, buttons, inline edits, reordering, relation tables | `can_view_any`, `can_view`, `can_create`, `can_update`, `can_delete`, `can_delete_any`, `can_restore*`, `can_force_delete*` |
| Custom pages and form pages | `Page::can_view`, `FormPage::can_save` |
| Custom actions | `Action::authorize(\|request, m: &M\| Box::pin(..))` per record, `authorize_request` for header actions |
| Inline-edit columns | `can_update`, narrowed by the column's `authorize` |
| Global search results | `can_view_any` and `can_view`; narrow early with `GlobalSearch::scope_using` |
| MCP tools | The same hooks, plus `Resource::mcp` and `Action::destructive()` |

- Put the rule in the policy and call it from the hook; do not duplicate the logic in the resource.
- `can_update`, `can_delete`, and action `authorize` run for each listed row. Keep policy methods to comparisons on the user and the model (`post.user_id == user.id`, a role on the user)—no queries.
- `show_in_navigation` and `visible` hide things; only the `can_*` hooks and `authorize` deny them. The built-in actions (`EditAction`, `DeleteAction`, ...) are already wired to the hooks; your own actions are not.
- A custom action added to a table is open to anyone who can see the row until it has `authorize`.

## Tenancy

With `panel.tenant::<Team>()`, every URL belongs to one tenant (`/admin/{team-slug}/posts`), everything the panel reads is limited to it, and everything it creates is given to it.

```rust
impl Tenant for Team {
    fn slug_column() -> Option<&'static str> {
        Some("slug")
    }

    async fn tenants(request: &Request) -> laravel::Result<Vec<Self>> {
        let user: Option<User> = request.user().await?;

        match user {
            Some(user) => user.teams().get().await,
            None => Ok(Vec::new()),
        }
    }
}
```

`Tenant::tenants` is the access control: a tenant it does not list is a 404 for that user. Add `tenant_registration::<TeamResource>()` and `tenant_profile::<TeamResource>()` for the "new team" and settings pages, and `tenant_domain("{tenant}.example.com")` for subdomains.

### Every Resource Declares Its Ownership

The panel refuses to boot when a resource's model has no tenant column and does not opt out, naming the fix. For each resource pick one:

| The model's rows... | Declare |
| --- | --- |
| have the column named after the tenant (`team_id` for `Team`) | nothing |
| use another column | `fn tenant_column() -> Option<String> { Some("organization_id".into()) }` |
| are owned through a parent | `fn tenant_ownership() -> Ownership { Ownership::through::<Post>("post_id", Ownership::auto()) }` |
| are shared by every tenant (countries, plans) | `fn without_tenant_scope() -> bool { true }` |

- The tenant column is hidden from the form and overwritten on save, but the resource's `Input` **must still declare it**: `pub team_id: Option<i64>`. Without it, created rows belong to no tenant.
- Add the column, a foreign key, and an index in the model's migration.

### In Your Own Code

The panel scopes its own queries. Yours are not scoped unless you ask:

```rust
use laravel_admin::tenancy;

let drafts = tenancy::query::<Post>().filter(Post::status.eq("draft")).count().await?;
```

- Use `tenancy::query::<M>()` instead of `M::query()` in widgets, navigation badges, action handlers, page props, form closures (`options_using`), and global-search scopes. Use `scope.query::<M>()` in scoped widgets and `tenancy::table_condition("posts")` for raw table queries.
- Read the tenant with `Team::current(&request)`, or `cx.tenant::<Team>()` in an action.
- `unique(Post::slug)` on a form field is unique per tenant; relationship selects offer only the tenant's rows. Opt out with `unique_without_tenant_scope` and `.without_tenant_scope()` for shared tables.
- Guard against leaks with a `TenantQueryAudit` test in its own test binary (see the `testing-admin-panels` skill), and test that one tenant's URL is a 404 for another tenant's user.
