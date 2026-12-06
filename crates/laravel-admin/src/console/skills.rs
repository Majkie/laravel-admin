use std::path::Path;

pub struct Skill {
    pub name: &'static str,
    pub summary: &'static str,
    pub files: &'static [SkillFile],
}

pub struct SkillFile {
    pub path: &'static str,
    pub contents: &'static str,
}

impl SkillFile {
    pub fn is_executable(&self) -> bool {
        self.path.ends_with(".sh")
    }
}

macro_rules! skill_file {
    ($skill:literal, $path:literal) => {
        SkillFile {
            path: $path,
            contents: include_str!(concat!("../../skills/", $skill, "/", $path)),
        }
    };
}

pub const SKILLS: &[Skill] = &[
    Skill {
        name: "building-admin-panels",
        summary: "Locating version-matched admin docs, the panel, resources, navigation, infolists, relation managers, and the generators.",
        files: &[
            skill_file!("building-admin-panels", "SKILL.md"),
            skill_file!("building-admin-panels", "scripts/docs-path.sh"),
        ],
    },
    Skill {
        name: "admin-forms",
        summary: "Form fields, layouts, validation, conditions, live fields, relationship selects, and uploads.",
        files: &[skill_file!("admin-forms", "SKILL.md")],
    },
    Skill {
        name: "admin-tables-and-actions",
        summary: "Table columns, filters, search, pagination, row/bulk/header actions, export, import, and soft deletes.",
        files: &[skill_file!("admin-tables-and-actions", "SKILL.md")],
    },
    Skill {
        name: "admin-pages-and-widgets",
        summary: "Custom pages, form pages, dashboard widgets, and React components inside the admin shell.",
        files: &[skill_file!("admin-pages-and-widgets", "SKILL.md")],
    },
    Skill {
        name: "admin-auth-and-tenancy",
        summary: "Panel login modes, `can_*` authorization hooks with policies, tenants, ownership, and tenant-aware queries.",
        files: &[skill_file!("admin-auth-and-tenancy", "SKILL.md")],
    },
    Skill {
        name: "testing-admin-panels",
        summary: "Feature tests for admin pages, actions, live forms, widgets, and tenant isolation.",
        files: &[skill_file!("testing-admin-panels", "SKILL.md")],
    },
];

/// `AGENTS.md` with a line for every skill it does not list yet, or `None` when it lists them all.
pub fn list_in_agents_md(agents_md: &str, skills_dir: &Path) -> Option<String> {
    let missing: Vec<String> = SKILLS
        .iter()
        .filter(|skill| !agents_md.contains(&format!("`{}`", skill.name)))
        .map(|skill| format!("- `{}` — {}", skill.name, skill.summary))
        .collect();
    if missing.is_empty() {
        return None;
    }

    let mut lines: Vec<String> = agents_md.lines().map(str::to_string).collect();
    match skills_section_end(&lines) {
        Some(end) => {
            lines.splice(end..end, missing);
        }
        None => {
            if lines.last().is_some_and(|line| !line.is_empty()) {
                lines.push(String::new());
            }
            lines.push("## Skills".into());
            lines.push(String::new());
            lines.push(format!(
                "Load the relevant skill under `{}/` when working on these areas:",
                skills_dir.display()
            ));
            lines.push(String::new());
            lines.extend(missing);
        }
    }

    let mut out = lines.join("\n");
    out.push('\n');
    Some(out)
}

/// The line after the last non-blank line of the `## Skills` section.
fn skills_section_end(lines: &[String]) -> Option<usize> {
    let heading = lines.iter().position(|line| line.trim() == "## Skills")?;
    let next_heading = lines[heading + 1..]
        .iter()
        .position(|line| line.starts_with('#'))
        .map_or(lines.len(), |offset| heading + 1 + offset);

    (heading..next_heading)
        .rev()
        .find(|&index| !lines[index].trim().is_empty())
        .map(|last| last + 1)
}
