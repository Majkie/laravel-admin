mod install;
mod resource;
mod scaffold;
mod schema;
mod skills;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use laravel::console::{Console, command};

pub use install::{
    EDITS, Edit, FRONTEND_DIR, Patch, declare_module, implement_account, import_styles, panel_stub, prepare_view,
    publish_frontend, published_version, register_provider, wire_inertia,
};
pub use resource::{Options, Related, resource_stub};
pub use scaffold::{page_stub, register_module, widget_stub};
pub use schema::{ColumnHint, ModelField, ModelInfo, column_hints, parse_model};
pub use skills::{SKILLS, Skill, SkillFile, list_in_agents_md};

#[command("make:admin-resource", about = "Generate an admin resource from a model's columns.")]
pub async fn make_admin_resource(
    #[arg(help = "The model, such as Post.")] name: String,
    #[arg(long, help = "Overwrite the resource if it already exists.")] force: bool,
    #[arg(long, help = "Print the resource instead of writing it.")] dry_run: bool,
    #[arg(long, help = "Include a read-only view page with an infolist.")] view: bool,
    #[arg(long, help = "The model's source file, when it is not src/models/<name>.rs.")] model: Option<PathBuf>,
    #[arg(long, help = "The application's root directory.")] root: Option<PathBuf>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let root = root.unwrap_or_else(|| PathBuf::from("."));
    let name = schema::pascal(name.trim_end_matches("Resource"));
    let module = resource::resource_file_name(&name);

    let model_path = model.unwrap_or_else(|| root.join("src/models").join(format!("{}.rs", schema::snake(&name))));
    let Some(info) = fs::read_to_string(&model_path)
        .ok()
        .and_then(|source| parse_model(&source, &name))
    else {
        console.error(format!(
            "Could not find the model `{name}` in {}.",
            model_path.display()
        ));
        return Ok(1);
    };

    let hints: BTreeMap<_, _> = column_hints(&root.join("database/migrations"), &info.table)
        .into_iter()
        .collect();
    let models_dir = root.join("src/models");
    let related = |stem: &str| related_model(&models_dir, stem);
    let options = Options {
        view,
        tenanted_app: app_is_tenanted(&models_dir),
    };
    let contents = scaffold::format(&root, resource_stub(&info, &hints, &related, &options));

    if dry_run {
        console.line(contents);
        return Ok(0);
    }

    let target = root.join("src/admin").join(format!("{module}.rs"));
    if target.exists() && !force {
        console.error(format!(
            "{} already exists. Use --force to overwrite it.",
            target.display()
        ));
        return Ok(1);
    }
    write(&target, &contents)?;
    register(&root, &module, &format!("{{{name}Input, {name}Resource}}"))?;

    console.success(format!("Created {}.", target.display()));
    console.line(format!("Add to the panel: .resource::<{name}Resource>()"));
    Ok(0)
}

#[command("make:admin-page", about = "Generate a custom admin page and its React component.")]
pub async fn make_admin_page(
    #[arg(help = "The page's name, such as Billing.")] name: String,
    #[arg(long, help = "Overwrite the page if it already exists.")] force: bool,
    #[arg(long, help = "Print the page instead of writing it.")] dry_run: bool,
    #[arg(long, help = "The application's root directory.")] root: Option<PathBuf>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let root = root.unwrap_or_else(|| PathBuf::from("."));
    let name = schema::pascal(&name);
    let module = schema::snake(&name);
    let contents = scaffold::format(&root, page_stub(&name));

    if dry_run {
        console.line(contents);
        return Ok(0);
    }

    let target = root.join("src/admin").join(format!("{module}.rs"));
    let component = root.join("resources/js/pages/admin").join(format!("{name}.tsx"));
    if (target.exists() || component.exists()) && !force {
        console.error(format!(
            "{} already exists. Use --force to overwrite it.",
            target.display()
        ));
        return Ok(1);
    }
    write(&target, &contents)?;
    write(&component, &scaffold::page_component(&name))?;
    register(&root, &module, &name)?;

    console.success(format!("Created {} and {}.", target.display(), component.display()));
    console.line(format!("Add to the panel: .page::<{name}>()"));
    Ok(0)
}

#[command("make:admin-widget", about = "Generate a dashboard widget.")]
pub async fn make_admin_widget(
    #[arg(help = "The widget's name, such as Revenue.")] name: String,
    #[arg(long, help = "Overwrite the widget if it already exists.")] force: bool,
    #[arg(long, help = "Print the widget instead of writing it.")] dry_run: bool,
    #[arg(long, help = "The application's root directory.")] root: Option<PathBuf>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let root = root.unwrap_or_else(|| PathBuf::from("."));
    let function = scaffold::widget_function(&name);
    let contents = scaffold::format(&root, widget_stub(&name));

    if dry_run {
        console.line(contents);
        return Ok(0);
    }

    let target = root.join("src/admin").join(format!("{function}.rs"));
    if target.exists() && !force {
        console.error(format!(
            "{} already exists. Use --force to overwrite it.",
            target.display()
        ));
        return Ok(1);
    }
    write(&target, &contents)?;
    register(&root, &function, &function)?;

    console.success(format!("Created {}.", target.display()));
    console.line(format!("Add to the panel: .widget({function}())"));
    Ok(0)
}

#[command("admin:skills", about = "Install or update the admin panel's agent skills.")]
pub async fn admin_skills(
    #[arg(long, help = "The skills directory, relative to the application's root.")] path: Option<PathBuf>,
    #[arg(long, help = "List what would change instead of writing it.")] dry_run: bool,
    #[arg(long, help = "The application's root directory.")] root: Option<PathBuf>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let root = root.unwrap_or_else(|| PathBuf::from("."));
    let skills_dir = path.unwrap_or_else(|| PathBuf::from(".agents/skills"));

    let changed = install_skills(&root, &skills_dir, dry_run, console)?;
    match (changed, dry_run) {
        (0, _) => console.success("The admin skills are up to date."),
        (_, true) => console.line("Nothing was written. Run without --dry-run to apply."),
        (_, false) => console.success(format!("Installed {} admin skills.", SKILLS.len())),
    }
    Ok(0)
}

#[command("admin:install", about = "Install the admin panel into the application.")]
pub async fn admin_install(
    #[arg(long = "no-npm", help = "Do not run the package manager.")] no_npm: bool,
    #[arg(long = "no-skills", help = "Do not install the agent skills.")] no_skills: bool,
    #[arg(long, help = "The application's root directory.")] root: Option<PathBuf>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let root = root.unwrap_or_else(|| PathBuf::from("."));
    let mut manual: Vec<String> = Vec::new();

    let files = publish_frontend(&root)?;
    console.line(format!("Published {files} frontend files to {FRONTEND_DIR}"));

    let user_model = install::user_model(&root);
    let login = match fs::read_to_string(&user_model).map(|source| implement_account(&source)) {
        Ok(Patch::Changed(contents)) => {
            write(&user_model, &contents)?;
            console.line("Updated src/models/user.rs");
            true
        }
        Ok(Patch::Unchanged) => true,
        Ok(Patch::Manual) | Err(_) => false,
    };

    let app_rs = root.join("src/app.rs");
    match fs::read_to_string(&app_rs).map(|source| register_provider(&source)) {
        Ok(Patch::Changed(contents)) => {
            write(&app_rs, &scaffold::format(&root, contents))?;
            console.line("Updated src/app.rs");
            let panel = root.join("src/admin/mod.rs");
            if !panel.exists() {
                write(&panel, &panel_stub(login))?;
                console.line("Created src/admin/mod.rs");
            }
            let lib_rs = root.join("src/lib.rs");
            match fs::read_to_string(&lib_rs).map(|source| declare_module(&source)) {
                Ok(Patch::Changed(contents)) => {
                    write(&lib_rs, &contents)?;
                    console.line("Updated src/lib.rs");
                }
                Ok(Patch::Unchanged) => {}
                Ok(Patch::Manual) | Err(_) => {
                    manual.push("src/lib.rs: declare the module with `pub mod admin;`".into())
                }
            }
            if !login {
                manual.push(
                    "src/admin/mod.rs: the panel has no login of its own. Implement `laravel_admin::Account` for \
                     your user model and call `.login::<User>()`, or keep your application's login."
                        .into(),
                );
            }
        }
        Ok(Patch::Unchanged) => {}
        Ok(Patch::Manual) | Err(_) => manual.push(
            "src/app.rs: register the provider with `providers.add(AdminServiceProvider::new(admin::panel));`".into(),
        ),
    }

    for edit in EDITS {
        let target = root.join(edit.path);
        match fs::read_to_string(&target).map(|source| (edit.patch)(&source)) {
            Ok(Patch::Changed(contents)) => {
                let contents = if edit.path.ends_with(".rs") {
                    scaffold::format(&root, contents)
                } else {
                    contents
                };
                write(&target, &contents)?;
                console.line(format!("Updated {}", edit.path));
            }
            Ok(Patch::Unchanged) => {}
            Ok(Patch::Manual) | Err(_) => manual.push(format!("{}: {}", edit.path, edit.manual)),
        }
    }

    if !no_skills {
        install_skills(&root, Path::new(".agents/skills"), false, console)?;
    }

    let (manager, add) = install::package_manager(&root);
    let paths = install::frontend_paths();
    let install_command = format!("{manager} {add} {}", paths.join(" "));
    if no_npm {
        manual.push(format!("install the frontend packages: `{install_command}`"));
    } else {
        console.line(format!("Running {install_command}"));
        let installed = std::process::Command::new(manager)
            .arg(add)
            .args(&paths)
            .current_dir(&root)
            .status()
            .is_ok_and(|status| status.success());
        if !installed {
            manual.push(format!("the package manager failed; run `{install_command}` yourself"));
        }
    }

    console.success("The admin panel is installed.");
    if !manual.is_empty() {
        console.line("");
        console.line("Finish these by hand:");
        for step in &manual {
            console.line(format!("  - {step}"));
        }
    }
    console.line("");
    console.line("Next:");
    console.line("  laravel migrate");
    if login {
        console.line("  laravel make:admin-user");
    }
    console.line("  laravel make:admin-resource <Model>");
    console.line("  laravel dev, then open /admin");
    Ok(0)
}

#[command("admin:publish", about = "Publish the admin panel's frontend packages again.")]
pub async fn admin_publish(
    #[arg(long, help = "The application's root directory.")] root: Option<PathBuf>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let root = root.unwrap_or_else(|| PathBuf::from("."));
    let files = publish_frontend(&root)?;
    console.success(format!("Published {files} frontend files to {FRONTEND_DIR}."));
    let (manager, _) = install::package_manager(&root);
    console.line(format!(
        "Run `{manager} install` if the packages' dependencies changed."
    ));
    Ok(0)
}

#[command("make:admin-user", about = "Create a user who can sign in to the admin panel.")]
pub async fn make_admin_user(
    #[arg(long, help = "The user's name.")] name: Option<String>,
    #[arg(long, help = "The user's email address.")] email: Option<String>,
    #[arg(long, help = "The user's password.")] password: Option<String>,
    #[arg(long, help = "The panel's id, when the application has several.")] panel: Option<String>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let panels = laravel::resolve::<crate::Panels>().await?;
    let Some(panel) = panels.find(panel.as_deref()) else {
        console.error("Could not tell which panel to use. Pass its id with --panel.");
        return Ok(1);
    };
    let Some(accounts) = panel.auth.installer() else {
        console.error("This panel has no login of its own. Call `.login::<User>()` on it first.");
        return Ok(1);
    };

    let name = match name {
        Some(name) => name,
        None => console.ask("Name").required(true).await?,
    };
    let email = match email {
        Some(email) => email,
        None => console.ask("Email address").required(true).await?,
    };
    let password = match password {
        Some(password) => password,
        None => console.password("Password").required(true).await?,
    };

    accounts.create_account(&name, &email, &password).await?;
    console.success(format!("Created {email}. Sign in at {}.", panel.login_url()));
    Ok(0)
}

/// Writes the skills that are missing or out of date and lists them in `AGENTS.md`. Returns how many
/// files changed.
fn install_skills(root: &Path, skills_dir: &Path, dry_run: bool, console: &mut Console) -> laravel::Result<usize> {
    let mut changed = 0;
    for skill in SKILLS {
        for file in skill.files {
            let relative = skills_dir.join(skill.name).join(file.path);
            let target = root.join(&relative);
            let verb = match fs::read_to_string(&target) {
                Ok(current) if current == file.contents => continue,
                Ok(_) => "Updated",
                Err(_) => "Created",
            };
            if !dry_run {
                write(&target, file.contents)?;
                if file.is_executable() {
                    make_executable(&target)?;
                }
            }
            console.line(format!("{verb} {}", relative.display()));
            changed += 1;
        }
    }

    let agents_md = root.join("AGENTS.md");
    let listed = fs::read_to_string(&agents_md)
        .ok()
        .and_then(|current| list_in_agents_md(&current, skills_dir));
    if let Some(contents) = listed {
        if !dry_run {
            write(&agents_md, &contents)?;
        }
        console.line("Updated AGENTS.md");
        changed += 1;
    }
    Ok(changed)
}

fn write(path: &Path, contents: &str) -> laravel::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, contents)?;
    Ok(())
}

fn register(root: &Path, module: &str, exports: &str) -> laravel::Result<()> {
    let mod_rs = root.join("src/admin/mod.rs");
    let current = fs::read_to_string(&mod_rs).unwrap_or_default();
    write(&mod_rs, &register_module(&current, module, exports))
}

fn related_model(models: &Path, stem: &str) -> Option<Related> {
    let model = schema::pascal(stem);
    let source = fs::read_to_string(models.join(format!("{stem}.rs"))).ok()?;
    let info = parse_model(&source, &model)?;
    let label = ["name", "title", "label", "email", "slug"]
        .into_iter()
        .find(|label| info.has(label))?;
    Some(Related {
        model,
        label: label.into(),
    })
}

fn app_is_tenanted(models: &Path) -> bool {
    fs::read_dir(models).into_iter().flatten().flatten().any(|entry| {
        fs::read_to_string(entry.path())
            .is_ok_and(|source| source.contains("pub team_id:") || source.contains("pub tenant_id:"))
    })
}

#[cfg(unix)]
fn make_executable(path: &Path) -> laravel::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    Ok(())
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> laravel::Result<()> {
    Ok(())
}
