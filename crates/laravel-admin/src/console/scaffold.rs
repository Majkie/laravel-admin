use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use super::schema::{pascal, snake};

pub fn format(root: &Path, source: String) -> String {
    let spawned = Command::new("rustfmt")
        .args(["--edition", "2024", "--config", "max_width=120"])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = spawned else {
        return source;
    };
    if let Some(mut stdin) = child.stdin.take()
        && stdin.write_all(source.as_bytes()).is_err()
    {
        return source;
    }
    match child.wait_with_output() {
        Ok(output) if output.status.success() => String::from_utf8(output.stdout).unwrap_or(source),
        _ => source,
    }
}

pub fn page_stub(name: &str) -> String {
    let name = pascal(name);
    let slug = snake(&name).replace('_', "-");
    let heading = super::schema::title(&snake(&name));
    format!(
        "use laravel::http::Request;
use laravel_admin::Page;
use serde_json::{{Map, Value}};

pub struct {name};

impl Page for {name} {{
    fn slug() -> String {{
        \"{slug}\".into()
    }}

    fn title() -> String {{
        \"{heading}\".into()
    }}

    fn component() -> String {{
        \"admin/{name}\".into()
    }}

    async fn props(_request: &Request) -> laravel::Result<Map<String, Value>> {{
        Ok(Map::new())
    }}
}}
"
    )
}

pub fn page_component(name: &str) -> String {
    let name = pascal(name);
    format!(
        "import {{ PageHeader }} from '@laravel-admin/react';

interface Props {{
    title: string;
}}

export default function {name}({{ title }}: Props) {{
    return <PageHeader title={{title}} />;
}}
"
    )
}

pub fn widget_stub(name: &str) -> String {
    let function = widget_function(name);
    let heading = super::schema::title(&snake(&pascal(name)));
    format!(
        "use laravel_admin::{{LazyWidget, Stat}};

pub fn {function}() -> LazyWidget {{
    LazyWidget::make(\"{function}\", |_request, _scope| async move {{
        Ok(Stat::make(\"{heading}\", 0).into())
    }})
}}
"
    )
}

pub fn widget_function(name: &str) -> String {
    let snake = snake(&pascal(name));
    if snake.ends_with("_widget") {
        snake
    } else {
        format!("{snake}_widget")
    }
}

pub fn register_module(mod_rs: &str, module: &str, exports: &str) -> String {
    let mut lines: Vec<String> = mod_rs.lines().map(str::to_string).collect();
    let module_line = format!("mod {module};");
    let export_line = format!("pub use {module}::{exports};");
    if lines.contains(&module_line) {
        return mod_rs.to_string();
    }
    insert_sorted(&mut lines, "mod ", &module_line, module);
    insert_sorted(&mut lines, "pub use ", &export_line, module);
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

fn insert_sorted(lines: &mut Vec<String>, prefix: &str, line: &str, module: &str) {
    let key = |line: &str| {
        line.strip_prefix(prefix)
            .map(|rest| rest.split([':', ';']).next().unwrap_or_default().to_string())
    };
    let same: Vec<usize> = (0..lines.len())
        .filter(|&index| key(&lines[index]).is_some())
        .filter(|&index| prefix != "mod " || !lines[index].starts_with("mod ") || lines[index].ends_with(';'))
        .collect();
    let position = match same
        .iter()
        .find(|&&index| key(&lines[index]).is_some_and(|key| key.as_str() > module))
    {
        Some(&index) => index,
        None => match same.last() {
            Some(&last) => last + 1,
            None => return insert_first(lines, prefix, line),
        },
    };
    lines.insert(position, line.to_string());
}

/// The first `mod` line goes to the top of the file and the first `pub use` line under the `mod`
/// lines, each as a block of its own.
fn insert_first(lines: &mut Vec<String>, prefix: &str, line: &str) {
    let position = if prefix == "mod " {
        0
    } else {
        lines
            .iter()
            .rposition(|line| line.starts_with("mod ") && line.ends_with(';'))
            .map_or(lines.len(), |last| last + 1)
    };
    let mut block = Vec::new();
    if position > 0 && lines.get(position - 1).is_some_and(|before| !before.is_empty()) {
        block.push(String::new());
    }
    block.push(line.to_string());
    if lines.get(position).is_some_and(|after| !after.is_empty()) {
        block.push(String::new());
    }
    lines.splice(position..position, block);
}

#[cfg(test)]
mod tests {
    use super::register_module;

    #[test]
    fn the_first_module_of_a_file_with_items_gets_its_own_blocks() {
        let mod_rs = "use laravel_admin::Panel;\n\npub fn panel(panel: Panel) -> Panel {\n    panel\n}\n";
        assert_eq!(
            register_module(mod_rs, "posts", "{PostInput, PostResource}"),
            "mod posts;\n\npub use posts::{PostInput, PostResource};\n\nuse laravel_admin::Panel;\n\npub fn panel(panel: Panel) -> Panel {\n    panel\n}\n"
        );
    }

    #[test]
    fn modules_stay_sorted() {
        let mod_rs = "mod authors;\nmod tags;\n\npub use authors::AuthorResource;\npub use tags::TagResource;\n";
        assert_eq!(
            register_module(mod_rs, "posts", "PostResource"),
            "mod authors;\nmod posts;\nmod tags;\n\npub use authors::AuthorResource;\npub use posts::PostResource;\npub use tags::TagResource;\n"
        );
        assert_eq!(
            register_module("", "posts", "PostResource"),
            "mod posts;\n\npub use posts::PostResource;\n"
        );
    }
}
