use std::fs;
use std::path::{Path, PathBuf};

use laravel::testing::prelude::*;
use laravel_admin::console::{SKILLS, list_in_agents_md};

const AGENTS_MD: &str =
    "# App\n\n## Skills\n\nLoad the relevant skill:\n\n- `inertia-frontend` — Pages.\n\n## Notes\n\nKeep me.\n";

fn project(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("laravel-admin-skills-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

#[laravel::test]
async fn it_installs_the_skills_and_lists_them_in_agents_md(app: Application) {
    let root = project("install");
    fs::write(root.join("AGENTS.md"), AGENTS_MD).unwrap();

    app.command_args(["admin:skills", "--root", root.to_str().unwrap()])
        .await
        .assert_successful()
        .assert_output_contains("Created .agents/skills/building-admin-panels/SKILL.md")
        .assert_output_contains("Updated AGENTS.md");

    for skill in SKILLS {
        for file in skill.files {
            let installed = root.join(".agents/skills").join(skill.name).join(file.path);
            assert_eq!(fs::read_to_string(installed).unwrap(), file.contents);
        }
    }

    let agents_md = fs::read_to_string(root.join("AGENTS.md")).unwrap();
    let skills = agents_md.find("- `inertia-frontend`").unwrap();
    let ours = agents_md.find("- `building-admin-panels` — ").unwrap();
    let notes = agents_md.find("## Notes").unwrap();
    assert!(skills < ours && ours < notes, "{agents_md}");
    assert!(agents_md.ends_with("Keep me.\n"));
}

#[laravel::test]
async fn running_it_again_updates_only_what_changed(app: Application) {
    let root = project("update");
    let root_arg = root.to_str().unwrap();
    app.command_args(["admin:skills", "--root", root_arg])
        .await
        .assert_successful();

    app.command_args(["admin:skills", "--root", root_arg])
        .await
        .assert_successful()
        .assert_output_missing("Updated")
        .assert_error_output_contains("up to date");

    let stale = root.join(".agents/skills/admin-forms/SKILL.md");
    fs::write(&stale, "old").unwrap();
    app.command_args(["admin:skills", "--root", root_arg, "--dry-run"])
        .await
        .assert_successful()
        .assert_output_contains("Updated .agents/skills/admin-forms/SKILL.md");
    assert_eq!(fs::read_to_string(&stale).unwrap(), "old");

    app.command_args(["admin:skills", "--root", root_arg])
        .await
        .assert_successful();
    assert_ne!(fs::read_to_string(&stale).unwrap(), "old");
}

#[laravel::test]
async fn it_installs_into_another_directory(app: Application) {
    let root = project("path");

    app.command_args([
        "admin:skills",
        "--root",
        root.to_str().unwrap(),
        "--path",
        ".claude/skills",
    ])
    .await
    .assert_successful();

    assert!(root.join(".claude/skills/testing-admin-panels/SKILL.md").exists());
    assert!(!root.join("AGENTS.md").exists());
}

#[test]
fn agents_md_gets_a_skills_section_when_it_has_none() {
    let listed = list_in_agents_md("# App\n", Path::new(".agents/skills")).unwrap();

    assert!(listed.starts_with("# App\n\n## Skills\n\nLoad the relevant skill under `.agents/skills/`"));
    assert_eq!(list_in_agents_md(&listed, Path::new(".agents/skills")), None);
}

#[test]
fn every_skill_is_named_after_its_directory_and_says_when_to_use_it() {
    for skill in SKILLS {
        let manual = skill.files.iter().find(|file| file.path == "SKILL.md").unwrap();
        let front_matter = manual
            .contents
            .strip_prefix("---\n")
            .unwrap()
            .split("\n---\n")
            .next()
            .unwrap();
        let description = front_matter
            .lines()
            .find_map(|line| line.strip_prefix("description: "))
            .unwrap();

        assert!(
            front_matter.contains(&format!("name: {}\n", skill.name)),
            "{}",
            skill.name
        );
        assert!(
            description.contains("Use when") && description.len() <= 1024,
            "{}",
            skill.name
        );
    }
}
