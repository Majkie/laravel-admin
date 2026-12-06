//! What `admin:install` does: it publishes the frontend packages into the application and wires the
//! panel into the files of a new application.
//!
//! Every edit is a function from the file's current text to a [`Patch`], so it is safe to run twice
//! and leaves a file it does not recognize alone.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The crate's frontend packages. They ship inside the crate, next to its source.
const PACKAGES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/packages");

/// Where the frontend packages are published, relative to the application's root.
pub const FRONTEND_DIR: &str = "resources/js/vendor/laravel-admin";

/// The packages, in the order a package manager must install them.
pub const FRONTEND_PACKAGES: [&str; 2] = ["core", "react"];

/// The same script as `themeScript` in `@laravel-admin/react`.
const THEME_SCRIPT: &str = "<script>(function(){try{var t=localStorage.getItem('admin-theme');if(t==='light'||t==='dark')document.documentElement.classList.add(t)}catch(e){}})()</script>";

/// The result of an edit to one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Patch {
    /// The new contents of the file.
    Changed(String),
    /// The file already has the edit.
    Unchanged,
    /// The file does not look like a new application's, so the edit is left to the developer.
    Manual,
}

/// Copies the frontend packages to [`FRONTEND_DIR`], replacing what was published before.
///
/// Returns how many files it wrote.
pub fn publish_frontend(root: &Path) -> io::Result<usize> {
    let source = Path::new(PACKAGES);
    if !source.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "the frontend packages are not at {}; run `cargo build` and try again",
                source.display()
            ),
        ));
    }
    let target = root.join(FRONTEND_DIR);
    if target.exists() {
        fs::remove_dir_all(&target)?;
    }
    copy_dir(source, &target)
}

/// The version of the frontend packages published in the application, if any.
#[must_use]
pub fn published_version(root: &Path) -> Option<String> {
    let manifest = fs::read_to_string(root.join(FRONTEND_DIR).join("react/package.json")).ok()?;
    let manifest: serde_json::Value = serde_json::from_str(&manifest).ok()?;
    manifest.get("version")?.as_str().map(str::to_owned)
}

fn copy_dir(source: &Path, target: &Path) -> io::Result<usize> {
    fs::create_dir_all(target)?;
    let mut written = 0;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let from = entry.path();
        let to = target.join(&*name);
        if from.is_dir() {
            if name != "node_modules" {
                written += copy_dir(&from, &to)?;
            }
        } else if !is_test_file(&name) {
            fs::copy(&from, &to)?;
            written += 1;
        }
    }
    Ok(written)
}

fn is_test_file(name: &str) -> bool {
    name.ends_with(".test.ts") || name.ends_with(".test.tsx") || name.ends_with("-cases.json")
}

/// The package manager of the application, from its lockfile, and the arguments that add local packages.
#[must_use]
pub fn package_manager(root: &Path) -> (&'static str, &'static str) {
    let has = |file: &str| root.join(file).exists();
    if has("bun.lock") || has("bun.lockb") {
        ("bun", "add")
    } else if has("pnpm-lock.yaml") {
        ("pnpm", "add")
    } else if has("yarn.lock") {
        ("yarn", "add")
    } else {
        ("npm", "install")
    }
}

/// The paths a package manager installs the frontend packages from.
#[must_use]
pub fn frontend_paths() -> Vec<String> {
    FRONTEND_PACKAGES
        .iter()
        .map(|package| format!("./{FRONTEND_DIR}/{package}"))
        .collect()
}

/// `src/admin/mod.rs` of a new application: the panel, with the built-in login when there is a user model.
#[must_use]
pub fn panel_stub(login: bool) -> String {
    let (import, login) = if login {
        ("\nuse crate::models::User;\n", ".login::<User>()")
    } else {
        ("", "")
    };
    format!(
        "use laravel_admin::Panel;
{import}
/// The admin panel. Register resources, pages and widgets here.
pub fn panel(panel: Panel) -> Panel {{
    panel.path(\"/admin\").name(\"Admin\"){login}
}}
"
    )
}

/// Declares the `admin` module in `src/lib.rs`.
#[must_use]
pub fn declare_module(lib_rs: &str) -> Patch {
    if lib_rs
        .lines()
        .any(|line| matches!(line.trim(), "mod admin;" | "pub mod admin;"))
    {
        return Patch::Unchanged;
    }
    let Some(first) = lib_rs
        .lines()
        .position(|line| line.starts_with("mod ") || line.starts_with("pub mod "))
    else {
        return Patch::Manual;
    };
    Patch::Changed(insert_lines(lib_rs, first, &["pub mod admin;"]))
}

/// The provider as the installation guide registers it, before the application has a panel of its own.
const BOOTSTRAP_PROVIDER: &str = "AdminServiceProvider::new(|panel| panel)";

/// Registers the provider in `src/app.rs`, or points the guide's bootstrap provider at `admin::panel`.
#[must_use]
pub fn register_provider(app_rs: &str) -> Patch {
    if app_rs.contains(BOOTSTRAP_PROVIDER) {
        let patched = app_rs.replace(BOOTSTRAP_PROVIDER, "AdminServiceProvider::new(admin::panel)");
        let Some(first_local) = patched.lines().position(|line| line.starts_with("use crate::")) else {
            return Patch::Manual;
        };
        return Patch::Changed(insert_lines(&patched, first_local, &["use crate::admin;"]));
    }
    if app_rs.contains("AdminServiceProvider") {
        return Patch::Unchanged;
    }
    if app_rs.contains(".with_providers(") {
        return Patch::Manual;
    }
    let lines: Vec<&str> = app_rs.lines().collect();
    let Some(configure) = lines.iter().position(|line| line.trim() == "Application::configure()") else {
        return Patch::Manual;
    };
    let Some(first_local) = lines.iter().position(|line| line.starts_with("use crate::")) else {
        return Patch::Manual;
    };
    let indent = " ".repeat(lines[configure].len() - lines[configure].trim_start().len() + 4);
    let provider = [
        format!("{indent}.with_providers(|providers| {{"),
        format!("{indent}    providers.add(AdminServiceProvider::new(admin::panel));"),
        format!("{indent}}})"),
    ];
    let provider: Vec<&str> = provider.iter().map(String::as_str).collect();

    let patched = insert_lines(app_rs, configure + 1, &provider);
    let patched = insert_lines(
        &patched,
        first_local,
        &["use laravel_admin::AdminServiceProvider;", "", "use crate::admin;"],
    );
    Patch::Changed(patched)
}

/// Implements [`Account`](crate::Account) for the `User` model of a new application.
#[must_use]
pub fn implement_account(user_rs: &str) -> Patch {
    if user_rs.contains("Account for User") {
        return Patch::Unchanged;
    }
    let is_new_user_model = [
        "pub struct User {",
        "pub name: String,",
        "pub email: String,",
        "pub password:",
    ]
    .iter()
    .all(|part| user_rs.contains(part));
    if !is_new_user_model {
        return Patch::Manual;
    }
    let mut patched = user_rs.trim_end().to_owned();
    patched.push_str(
        "

impl laravel_admin::Account for User {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn email(&self) -> String {
        self.email.clone()
    }

    async fn update_profile(&mut self, name: &str, email: &str) -> laravel::Result<()> {
        laravel::model::update!(self { name, email }).await?;
        Ok(())
    }

    async fn email_taken(email: &str, except: Option<&Self>) -> laravel::Result<bool> {
        let mut query = User::query().filter(User::email.eq(email));
        if let Some(user) = except {
            query = query.filter(User::id.ne(user.id));
        }
        query.exists().await
    }

    async fn register(name: &str, email: &str, password: &laravel::hash::Password) -> laravel::Result<Self> {
        laravel::model::create!(User { name, email, password }).await
    }
}
",
    );
    Patch::Changed(patched)
}

/// Imports the panel's styles in `resources/css/app.css`.
#[must_use]
pub fn import_styles(app_css: &str) -> Patch {
    if app_css.contains("@laravel-admin/react/styles.css") {
        return Patch::Unchanged;
    }
    let Some(tailwind) = app_css.lines().position(|line| {
        let line = line.trim();
        line.starts_with("@import") && line.contains("tailwindcss")
    }) else {
        return Patch::Manual;
    };
    Patch::Changed(insert_lines(
        app_css,
        tailwind + 1,
        &["@import '@laravel-admin/react/styles.css';"],
    ))
}

/// Gives the admin pages their layout and resolver in `resources/js/app.tsx`.
#[must_use]
pub fn wire_inertia(app_tsx: &str) -> Patch {
    if app_tsx.contains("resolveAdminPage") {
        return Patch::Unchanged;
    }
    let lines: Vec<&str> = app_tsx.lines().collect();
    let create = lines
        .iter()
        .position(|line| line.trim_end().ends_with("createInertiaApp({"));
    let last_import = lines.iter().rposition(|line| line.starts_with("import "));
    let customized = lines.iter().any(|line| {
        let line = line.trim_start();
        line.starts_with("resolve:") || line.starts_with("resolve(") || line.starts_with("layout:")
    });
    let (Some(create), Some(last_import), false) = (create, last_import, customized) else {
        return Patch::Manual;
    };
    if last_import > create {
        return Patch::Manual;
    }
    let patched = insert_lines(
        app_tsx,
        create + 1,
        &[
            "    layout: adminLayout,",
            "    resolve: (name) => resolveAdminPage(name, import.meta.glob('./pages/**/*.tsx')),",
        ],
    );
    Patch::Changed(insert_lines(
        &patched,
        last_import + 1,
        &["import { adminLayout, resolveAdminPage } from '@laravel-admin/react/layout';"],
    ))
}

/// Prepares `resources/views/app.html`: the theme script, and a `vite()` call that does not expect
/// every page component to be a file of the application.
#[must_use]
pub fn prepare_view(app_html: &str) -> Patch {
    let mut patched = app_html.to_owned();

    let per_page = "{{ vite(\"resources/js/app.tsx\", \"resources/js/pages/\" ~ page.component ~ \".tsx\") }}";
    if patched.contains(per_page) {
        patched = patched.replace(per_page, "{{ vite(\"resources/js/app.tsx\") }}");
    }

    if !patched.contains("admin-theme") {
        let lines: Vec<&str> = patched.lines().collect();
        let Some(anchor) = lines
            .iter()
            .position(|line| line.contains("vite_react_refresh()") || line.contains("{{ vite("))
            .or_else(|| lines.iter().position(|line| line.contains("</head>")))
        else {
            return Patch::Manual;
        };
        let indent = " ".repeat(lines[anchor].len() - lines[anchor].trim_start().len());
        let script = format!("{indent}{THEME_SCRIPT}");
        patched = insert_lines(&patched, anchor, &[&script]);
    }

    if patched == app_html {
        Patch::Unchanged
    } else {
        Patch::Changed(patched)
    }
}

/// `source` with `lines` inserted before the line at `index`.
fn insert_lines(source: &str, index: usize, lines: &[&str]) -> String {
    let mut all: Vec<&str> = source.lines().collect();
    let index = index.min(all.len());
    all.splice(index..index, lines.iter().copied());
    let mut out = all.join("\n");
    out.push('\n');
    out
}

/// One file of the application and the edit `admin:install` makes to it.
pub struct Edit {
    pub path: &'static str,
    pub patch: fn(&str) -> Patch,
    /// What to do by hand when the file is not a new application's.
    pub manual: &'static str,
}

/// The edits to the files every new application has.
pub const EDITS: &[Edit] = &[
    Edit {
        path: "resources/css/app.css",
        patch: import_styles,
        manual: "add `@import '@laravel-admin/react/styles.css';` after the Tailwind import",
    },
    Edit {
        path: "resources/js/app.tsx",
        patch: wire_inertia,
        manual: "pass `layout: adminLayout` and a `resolve` that calls `resolveAdminPage` to `createInertiaApp`",
    },
    Edit {
        path: "resources/views/app.html",
        patch: prepare_view,
        manual: "load only `resources/js/app.tsx` with `vite()` and add the theme script to `<head>`",
    },
];

/// The user model `login::<User>()` expects in a new application.
pub fn user_model(root: &Path) -> PathBuf {
    root.join("src/models/user.rs")
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP_RS: &str = "use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};

use crate::models::User;
use crate::routes;

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
}
";

    fn changed(patch: Patch) -> String {
        match patch {
            Patch::Changed(contents) => contents,
            other => panic!("expected a change, got {other:?}"),
        }
    }

    #[test]
    fn the_provider_is_registered_once() {
        let patched = changed(register_provider(APP_RS));
        assert!(patched.contains(
            "    Application::configure()
        .with_providers(|providers| {
            providers.add(AdminServiceProvider::new(admin::panel));
        })
        .with_migrations(migrations())"
        ));
        assert!(
            patched.contains("use laravel_admin::AdminServiceProvider;\n\nuse crate::admin;\nuse crate::models::User;")
        );
        assert_eq!(register_provider(&patched), Patch::Unchanged);
    }

    #[test]
    fn the_bootstrap_provider_is_pointed_at_the_panel() {
        let app_rs = APP_RS.replace(
            ".with_migrations(migrations())",
            ".with_providers(|providers| {
            providers.add(laravel_admin::AdminServiceProvider::new(|panel| panel));
        })",
        );
        let patched = changed(register_provider(&app_rs));
        assert!(patched.contains("providers.add(laravel_admin::AdminServiceProvider::new(admin::panel));"));
        assert!(patched.contains("use crate::admin;\nuse crate::models::User;"));
        assert_eq!(register_provider(&patched), Patch::Unchanged);
    }

    #[test]
    fn an_application_with_its_own_providers_is_left_alone() {
        let app_rs = APP_RS.replace(".with_migrations(migrations())", ".with_providers(|providers| {})");
        assert_eq!(register_provider(&app_rs), Patch::Manual);
    }

    #[test]
    fn the_module_is_declared_once() {
        let patched = changed(declare_module("mod app;\npub mod config;\n"));
        assert_eq!(patched, "pub mod admin;\nmod app;\npub mod config;\n");
        assert_eq!(declare_module(&patched), Patch::Unchanged);
    }

    #[test]
    fn the_styles_follow_tailwind() {
        let patched = changed(import_styles("@import 'tailwindcss';\n\n@source '../js';\n"));
        assert_eq!(
            patched,
            "@import 'tailwindcss';\n@import '@laravel-admin/react/styles.css';\n\n@source '../js';\n"
        );
        assert_eq!(import_styles(&patched), Patch::Unchanged);
        assert_eq!(import_styles("body {}\n"), Patch::Manual);
    }

    #[test]
    fn inertia_gets_the_layout_and_the_resolver() {
        let app_tsx = "import '../css/app.css';
import { createInertiaApp, router } from '@inertiajs/react';

void createInertiaApp({
    serverHead: true,
});
";
        let patched = changed(wire_inertia(app_tsx));
        assert_eq!(
            patched,
            "import '../css/app.css';
import { createInertiaApp, router } from '@inertiajs/react';
import { adminLayout, resolveAdminPage } from '@laravel-admin/react/layout';

void createInertiaApp({
    layout: adminLayout,
    resolve: (name) => resolveAdminPage(name, import.meta.glob('./pages/**/*.tsx')),
    serverHead: true,
});
"
        );
        assert_eq!(wire_inertia(&patched), Patch::Unchanged);
    }

    #[test]
    fn a_custom_resolver_is_left_alone() {
        let app_tsx = "import { createInertiaApp } from '@inertiajs/react';

void createInertiaApp({
    resolve: (name) => pages[name],
});
";
        assert_eq!(wire_inertia(app_tsx), Patch::Manual);
    }

    #[test]
    fn the_view_loads_one_entry_and_the_theme_script() {
        let app_html = "<html>
    <head>
        {{ vite_react_refresh() }}
        {{ vite(\"resources/js/app.tsx\", \"resources/js/pages/\" ~ page.component ~ \".tsx\") }}
    </head>
</html>
";
        let patched = changed(prepare_view(app_html));
        assert!(patched.contains("        <script>(function(){try{var t=localStorage.getItem('admin-theme')"));
        assert!(patched.contains("        {{ vite(\"resources/js/app.tsx\") }}\n"));
        assert_eq!(prepare_view(&patched), Patch::Unchanged);
    }

    #[test]
    fn the_account_is_implemented_once() {
        let user_rs = "#[model]
pub struct User {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub password: PasswordHash,
}
";
        let patched = changed(implement_account(user_rs));
        assert!(patched.contains("impl laravel_admin::Account for User {"));
        assert_eq!(implement_account(&patched), Patch::Unchanged);
        assert_eq!(implement_account("pub struct Member {}\n"), Patch::Manual);
    }

    #[test]
    fn the_frontend_packages_have_the_version_of_the_crate() {
        for package in FRONTEND_PACKAGES {
            let manifest = fs::read_to_string(Path::new(PACKAGES).join(package).join("package.json")).unwrap();
            let manifest: serde_json::Value = serde_json::from_str(&manifest).unwrap();
            assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"), "{package}/package.json");
        }
    }

    #[test]
    fn publishing_replaces_the_packages_and_leaves_their_tests_behind() {
        let root = std::env::temp_dir().join(format!("laravel-admin-publish-{}", std::process::id()));
        let stale = root.join(FRONTEND_DIR).join("react/src/stale.ts");
        fs::create_dir_all(stale.parent().unwrap()).unwrap();
        fs::write(&stale, "").unwrap();

        let written = publish_frontend(&root).unwrap();

        let published = root.join(FRONTEND_DIR);
        assert!(written > 100);
        assert!(!stale.exists());
        assert!(published.join("react/src/index.ts").exists());
        assert!(published.join("core/src/form/condition.ts").exists());
        assert!(!published.join("core/src/form/condition.test.ts").exists());
        assert!(!published.join("core/src/form/condition-cases.json").exists());
        assert_eq!(published_version(&root).as_deref(), Some(env!("CARGO_PKG_VERSION")));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_panel_stub_signs_in_with_the_user_model() {
        assert!(panel_stub(true).contains(".login::<User>()"));
        assert!(!panel_stub(false).contains("User"));
    }
}
