use laravel::validation::Rule;
use serde_json::{Map, Value, json};

#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Constraints {
    pub min_length: Option<u64>,
    pub max_length: Option<u64>,
    pub minimum: Option<f64>,
    pub maximum: Option<f64>,
    pub min_items: Option<u64>,
    pub max_items: Option<u64>,
    pub format: Option<&'static str>,
    pub pattern: Option<String>,
    pub one_of: Option<Vec<String>>,
    pub integer: bool,
    pub numeric: bool,
    pub notes: Vec<String>,
}

impl Constraints {
    pub fn of(rules: &[Rule]) -> Self {
        let mut constraints = Self::default();
        for rule in rules {
            constraints.apply(&kind_of(rule));
        }
        constraints
    }

    fn apply(&mut self, kind: &str) {
        let (name, args) = split(kind);
        match name {
            "FromType" => self.apply(args.trim().trim_start_matches("Box").trim_matches(['(', ')'])),
            "MinLength" => self.min_length = number(args).map(|n| n as u64),
            "MaxLength" => self.max_length = number(args).map(|n| n as u64),
            "MinItems" => self.min_items = number(args).map(|n| n as u64),
            "MaxItems" => self.max_items = number(args).map(|n| n as u64),
            "MinValue" => {
                self.numeric = true;
                self.minimum = number(args).filter(|n| n.abs() < 1e300);
            }
            "MaxValue" => {
                self.numeric = true;
                self.maximum = number(args).filter(|n| n.abs() < 1e300);
            }
            "Between" => {
                self.numeric = true;
                let mut numbers = numbers(args).into_iter();
                self.minimum = numbers.next();
                self.maximum = numbers.next();
            }
            "Decimal" if number(args) == Some(0.0) => self.integer = true,
            "Decimal" | "DecimalBetween" => self.numeric = true,
            "Email" => self.format = Some("email"),
            "UrlSchemes" => self.format = Some("uri"),
            "Uuid" => self.format = Some("uuid"),
            "Date" => self.format = Some("date"),
            "DateTime" => self.format = Some("date-time"),
            "Ipv4" => self.format = Some("ipv4"),
            "Ipv6" => self.format = Some("ipv6"),
            "Ip" => self.notes.push("an IP address".into()),
            "HexColor" => self.pattern = Some("^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$".into()),
            "Regex" => self.pattern = strings(args).into_iter().next().map(|pattern| translate(&pattern)),
            "OneOf" => self.one_of = Some(strings(args)),
            "Digits" => self
                .notes
                .push(format!("exactly {} digits", args.trim_matches(['(', ')']))),
            "Ulid" => self.notes.push("a ULID".into()),
            "Json" => self.notes.push("a JSON document".into()),
            "TodayOrAfter" | "AfterToday" => self.notes.push("today or later".into()),
            "TodayOrBefore" | "BeforeToday" => self.notes.push("today or earlier".into()),
            "Accepted" => self.notes.push("must be accepted (true)".into()),
            "Confirmed" => self.notes.push("needs a matching `_confirmation` value".into()),
            _ => {}
        }
    }

    pub fn apply_to_string(&self, schema: &mut Map<String, Value>) {
        if let Some(min) = self.min_length {
            schema.insert("minLength".into(), min.into());
        }
        if let Some(max) = self.max_length {
            schema.insert("maxLength".into(), max.into());
        }
        if let Some(format) = self.format {
            schema.insert("format".into(), format.into());
        }
        if let Some(pattern) = &self.pattern {
            schema.insert("pattern".into(), pattern.clone().into());
        }
    }

    pub fn apply_to_number(&self, schema: &mut Map<String, Value>) {
        if let Some(min) = self.minimum {
            schema.insert("minimum".into(), json!(min));
        }
        if let Some(max) = self.maximum {
            schema.insert("maximum".into(), json!(max));
        }
    }

    pub fn apply_to_array(&self, schema: &mut Map<String, Value>) {
        if let Some(min) = self.min_items {
            schema.insert("minItems".into(), min.into());
        }
        if let Some(max) = self.max_items {
            schema.insert("maxItems".into(), max.into());
        }
    }
}

fn kind_of(rule: &Rule) -> String {
    let text = format!("{rule:?}");
    let start = text.find("kind: ").map_or(0, |at| at + "kind: ".len());
    let end = text.rfind(", message:").unwrap_or(text.len());
    text[start..end.max(start)].to_owned()
}

fn split(kind: &str) -> (&str, &str) {
    let kind = kind.trim();
    let end = kind
        .find(|character: char| !(character.is_alphanumeric() || character == '_'))
        .unwrap_or(kind.len());
    (&kind[..end], &kind[end..])
}

fn numbers(text: &str) -> Vec<f64> {
    let mut found = Vec::new();
    let mut current = String::new();
    let flush = |current: &mut String, found: &mut Vec<f64>| {
        if let Ok(number) = current.parse::<f64>() {
            found.push(number);
        }
        current.clear();
    };
    for character in text.chars() {
        if character.is_ascii_digit() || matches!(character, '-' | '.' | 'e' | 'E' | '+') {
            current.push(character);
        } else {
            flush(&mut current, &mut found);
        }
    }
    flush(&mut current, &mut found);
    found
}

fn number(text: &str) -> Option<f64> {
    numbers(text).into_iter().next()
}

fn strings(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        if character != '"' {
            continue;
        }
        let mut current = String::new();
        while let Some(character) = characters.next() {
            match character {
                '\\' => match characters.next() {
                    Some('n') => current.push('\n'),
                    Some('t') => current.push('\t'),
                    Some('r') => current.push('\r'),
                    Some('u') => {
                        let digits: String = characters
                            .by_ref()
                            .skip_while(|c| *c == '{')
                            .take_while(|c| *c != '}')
                            .collect();
                        if let Some(decoded) = u32::from_str_radix(&digits, 16).ok().and_then(char::from_u32) {
                            current.push(decoded);
                        }
                    }
                    Some(other) => current.push(other),
                    None => break,
                },
                '"' => break,
                other => current.push(other),
            }
        }
        found.push(current);
    }
    found
}

fn translate(pattern: &str) -> String {
    pattern
        .replace("\\A", "^")
        .replace("\\z", "$")
        .replace("\\Z", "$")
        .replace("(?i)", "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_common_rules() {
        let constraints = Constraints::of(&[
            Rule::required(),
            Rule::max_length(255),
            Rule::min_length(3),
            Rule::email(),
            Rule::one_of(["a", "b"]),
            Rule::min_value(1.5),
            Rule::max_value(10),
            Rule::min_items(2),
            Rule::max_items(4),
            Rule::decimal(0),
        ]);
        assert_eq!(constraints.max_length, Some(255));
        assert_eq!(constraints.min_length, Some(3));
        assert_eq!(constraints.format, Some("email"));
        assert_eq!(constraints.one_of, Some(vec!["a".into(), "b".into()]));
        assert_eq!(constraints.minimum, Some(1.5));
        assert_eq!(constraints.maximum, Some(10.0));
        assert_eq!(constraints.min_items, Some(2));
        assert_eq!(constraints.max_items, Some(4));
        assert!(constraints.integer);
        let pattern = Constraints::of(&[Rule::regex(r"\A[0-9]+\z").unwrap()]);
        assert_eq!(pattern.pattern.as_deref(), Some("^[0-9]+$"));
        assert_eq!(Constraints::of(&[Rule::min_value(f64::MIN)]).minimum, None);
    }
}
