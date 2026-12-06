use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct ModelField {
    pub name: String,
    pub ty: String,
    pub nullable: bool,
    pub has_default: bool,
}

impl ModelField {
    pub fn inner(&self) -> &str {
        &self.ty
    }
}

#[derive(Debug, Clone)]
pub struct ModelInfo {
    pub name: String,
    pub table: String,
    pub fields: Vec<ModelField>,
}

impl ModelInfo {
    pub fn has(&self, column: &str) -> bool {
        self.fields.iter().any(|field| field.name == column)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ColumnHint {
    pub kind: String,
    pub length: Option<usize>,
    pub default: Option<String>,
}

const RELATIONS: [&str; 7] = [
    "BelongsToMany<",
    "BelongsTo<",
    "HasManyThrough<",
    "HasMany<",
    "HasOne<",
    "Morph",
    "Has",
];

pub fn parse_model(source: &str, name: &str) -> Option<ModelInfo> {
    let marker = format!("pub struct {name} ");
    let start = source.find(&marker)?;
    let header = &source[..start];
    let table = header
        .lines()
        .rev()
        .take_while(|line| !line.trim().is_empty() || line.trim_start().starts_with("#["))
        .find_map(|line| quoted_after(line, "table = \""))
        .unwrap_or_else(|| plural(&snake(name)));
    let body_start = start + source[start..].find('{')? + 1;
    let body = &source[body_start..];
    let body = &body[..body.find("\n}")?];

    let mut fields = Vec::new();
    let mut default = false;
    for line in body.lines().map(str::trim) {
        if line == "#[default]" {
            default = true;
        } else if let Some(rest) = line.strip_prefix("pub ") {
            let (field, ty) = rest.split_once(':')?;
            let ty = ty.trim().trim_end_matches(',').trim();
            if !RELATIONS.iter().any(|relation| ty.starts_with(relation)) {
                let (nullable, inner) = match ty.strip_prefix("Option<").and_then(|ty| ty.strip_suffix('>')) {
                    Some(inner) => (true, inner.trim()),
                    None => (false, ty),
                };
                fields.push(ModelField {
                    name: field.trim().into(),
                    ty: inner.into(),
                    nullable,
                    has_default: default,
                });
            }
            default = false;
        } else if !line.starts_with("#[") && !line.starts_with("//") {
            default = false;
        }
    }

    Some(ModelInfo {
        name: name.into(),
        table,
        fields,
    })
}

pub fn column_hints(migrations: &Path, table: &str) -> HashMap<String, ColumnHint> {
    let mut files: Vec<_> = fs::read_dir(migrations)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
        .collect();
    files.sort();

    let mut hints = HashMap::new();
    for file in files {
        if let Ok(source) = fs::read_to_string(file) {
            collect_hints(&source, table, &mut hints);
        }
    }
    hints
}

fn collect_hints(source: &str, table: &str, hints: &mut HashMap<String, ColumnHint>) {
    let mut current = String::new();
    let mut lines = source.lines().map(str::trim);
    while let Some(line) = lines.next() {
        if let Some(name) = quoted_after(line, ".create(\"").or_else(|| quoted_after(line, ".table(\"")) {
            current = name;
        }
        let Some(call) = line.strip_prefix("table.") else {
            continue;
        };
        if current != table {
            continue;
        }
        let mut statement = line.to_string();
        while !statement.ends_with(';') && !statement.ends_with("});") {
            match lines.next() {
                Some(next) => statement.push_str(next),
                None => break,
            }
        }
        let Some((kind, rest)) = call.split_once('(') else {
            continue;
        };
        let Some(column) = quoted_after(rest, "\"") else {
            continue;
        };
        if column.is_empty() {
            continue;
        }
        hints.insert(
            column,
            ColumnHint {
                kind: kind.into(),
                length: number_after(&statement, ".length("),
                default: quoted_after(&statement, ".default(\""),
            },
        );
    }
}

fn quoted_after(text: &str, marker: &str) -> Option<String> {
    let rest = &text[text.find(marker)? + marker.len()..];
    Some(rest[..rest.find('"')?].to_string())
}

fn number_after(text: &str, marker: &str) -> Option<usize> {
    let rest = &text[text.find(marker)? + marker.len()..];
    rest[..rest.find(')')?].trim().parse().ok()
}

pub fn snake(name: &str) -> String {
    let mut out = String::new();
    for (index, character) in name.chars().enumerate() {
        if character.is_uppercase() {
            if index > 0 && !out.ends_with('_') {
                out.push('_');
            }
            out.extend(character.to_lowercase());
        } else {
            out.push(character);
        }
    }
    out
}

pub fn pascal(name: &str) -> String {
    name.split(['_', '-', ' '])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut characters = word.chars();
            characters
                .next()
                .map(|first| first.to_uppercase().chain(characters).collect::<String>())
                .unwrap_or_default()
        })
        .collect()
}

pub fn plural(word: &str) -> String {
    let consonant_y = word
        .strip_suffix('y')
        .and_then(|stem| stem.chars().last())
        .is_some_and(|before| !"aeiou".contains(before));
    if consonant_y {
        format!("{}ies", &word[..word.len() - 1])
    } else if ["s", "x", "ch", "sh"].iter().any(|suffix| word.ends_with(suffix)) {
        format!("{word}es")
    } else {
        format!("{word}s")
    }
}

pub fn title(word: &str) -> String {
    let words = word.replace('_', " ");
    let mut characters = words.chars();
    characters
        .next()
        .map(|first| first.to_uppercase().chain(characters).collect())
        .unwrap_or_default()
}
