#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DomainPattern {
    prefix: String,
    suffix: String,
    port: Option<String>,
}

impl DomainPattern {
    pub fn parse(pattern: &str) -> Self {
        let pattern = pattern.trim().to_lowercase();
        let (host, port) = split_port(&pattern);
        let (prefix, suffix) = host.split_once("{tenant}").unwrap_or_else(|| {
            panic!("the tenant domain `{pattern}` must contain `{{tenant}}`, such as `{{tenant}}.example.com`")
        });
        assert!(
            !suffix.contains("{tenant}") && !prefix.contains('{') && !suffix.contains('{'),
            "the tenant domain `{pattern}` may only contain `{{tenant}}` once and no other parameter"
        );
        Self {
            prefix: prefix.to_owned(),
            suffix: suffix.to_owned(),
            port: port.map(str::to_owned),
        }
    }

    pub fn slug(&self, host: &str) -> Option<String> {
        let host = host.to_lowercase();
        let host = split_port(&host).0;
        let slug = host.strip_prefix(&self.prefix)?.strip_suffix(&self.suffix)?;
        let valid = !slug.is_empty() && !slug.contains('.') && !slug.contains('/');
        valid.then(|| slug.to_owned())
    }

    pub fn host(&self, slug: &str) -> String {
        format!("{}{slug}{}", self.prefix, self.suffix)
    }

    pub fn port(&self) -> Option<&str> {
        self.port.as_deref()
    }
}

fn split_port(host: &str) -> (&str, Option<&str>) {
    match host.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()) => (host, Some(port)),
        _ => (host, None),
    }
}

pub(crate) fn split_origin(origin: &str) -> (&str, Option<&str>) {
    let (scheme, rest) = origin.split_once("://").unwrap_or(("http", origin));
    (scheme, split_port(rest).1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_and_builds_hosts() {
        let pattern = DomainPattern::parse("{tenant}.example.com:8000");
        assert_eq!(pattern.slug("acme.example.com"), Some("acme".into()));
        assert_eq!(pattern.slug("ACME.example.com:8000"), Some("acme".into()));
        assert_eq!(pattern.slug("example.com"), None);
        assert_eq!(pattern.slug("a.b.example.com"), None);
        assert_eq!(pattern.slug("acme.other.com"), None);
        assert_eq!(pattern.host("globex"), "globex.example.com");
        assert_eq!(pattern.port(), Some("8000"));
    }

    #[test]
    fn splits_origins() {
        assert_eq!(split_origin("https://acme.test:8443"), ("https", Some("8443")));
        assert_eq!(split_origin("http://acme.test"), ("http", None));
    }
}
