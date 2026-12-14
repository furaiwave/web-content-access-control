//! Pure decision logic: no I/O, so every rule of the access policy is unit-testable.

use std::collections::HashSet;

use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};
use url::{Host, Url};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleKind {
    Domain,
    Keyword,
    UrlPrefix,
}

impl RuleKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Domain => "domain",
            Self::Keyword => "keyword",
            Self::UrlPrefix => "url_prefix",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value {
            "keyword" => Self::Keyword,
            "url_prefix" => Self::UrlPrefix,
            _ => Self::Domain,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Allow,
    Block,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Block => "block",
        }
    }

    pub fn from_db(value: &str) -> Self {
        if value == "allow" {
            Self::Allow
        } else {
            Self::Block
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Everything is allowed unless a block rule applies.
    Blocklist,
    /// Everything is blocked unless an allow rule applies.
    Allowlist,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Blocklist => "blocklist",
            Self::Allowlist => "allowlist",
        }
    }

    pub fn from_db(value: &str) -> Self {
        if value == "allowlist" {
            Self::Allowlist
        } else {
            Self::Blocklist
        }
    }
}

#[derive(Debug, Clone)]
pub struct Rule {
    pub id: i64,
    pub kind: RuleKind,
    pub pattern: String,
    pub action: Action,
    /// `None` means the rule applies to every group.
    pub category_id: Option<i64>,
}

#[derive(Debug)]
pub struct Policy {
    pub mode: Mode,
    pub blocked_categories: HashSet<i64>,
}

#[derive(Debug)]
pub struct Target {
    pub host: String,
    /// `host[:port]/path[?query]`, decoded and lowercased.
    pub location: String,
    /// `scheme://` + location.
    pub url: String,
    /// Other readings of `url` that keyword rules must see too.
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    AllowRule,
    BlockRule,
    NotInAllowlist,
    Default,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AllowRule => "allow_rule",
            Self::BlockRule => "block_rule",
            Self::NotInAllowlist => "not_in_allowlist",
            Self::Default => "default",
        }
    }
}

#[derive(Debug)]
pub struct Verdict<'a> {
    pub allowed: bool,
    pub reason: Reason,
    pub rule: Option<&'a Rule>,
}

pub fn parse_target(input: &str) -> Result<Target, String> {
    let input = input.trim();
    let with_scheme = if input.contains("://") {
        input.to_owned()
    } else {
        format!("http://{input}")
    };
    let url = Url::parse(&with_scheme).map_err(|e| format!("invalid URL: {e}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("only http and https URLs are supported".into());
    }
    let host = url
        .host_str()
        .map(|h| h.trim_end_matches('.').to_owned())
        .filter(|h| !h.is_empty())
        .ok_or("URL has no host")?;

    let mut location = host.clone();
    if let Some(port) = url.port() {
        location.push_str(&format!(":{port}"));
    }
    location.push_str(url.path());
    if let Some(query) = url.query() {
        location.push('?');
        location.push_str(query);
    }
    let decode = |text: &str| percent_decode_str(text).decode_utf8_lossy().to_lowercase();
    // In a query `+` usually means a space. It must be replaced before decoding,
    // so that an encoded `%2B` stays a plus.
    let spaced = location
        .split_once('?')
        .filter(|(_, query)| query.contains('+'))
        .map(|(path, query)| decode(&format!("{path}?{}", query.replace('+', " "))));
    let location = decode(&location);

    let mut aliases = Vec::new();
    aliases.extend(spaced.map(|s| format!("{}://{s}", url.scheme())));
    let url = format!("{}://{location}", url.scheme());
    // Non-ASCII host names arrive as punycode, which no keyword would match.
    if host.contains("xn--") {
        let (unicode, _) = idna::domain_to_unicode(&host);
        let readable: Vec<String> = std::iter::once(&url)
            .chain(&aliases)
            .map(|text| text.replacen(&host, &unicode, 1))
            .collect();
        aliases.extend(readable);
    }

    Ok(Target {
        host,
        location,
        url,
        aliases,
    })
}

/// Brings a user-entered pattern to the same form `parse_target` produces.
pub fn normalize_pattern(kind: RuleKind, raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("pattern must not be empty".into());
    }
    match kind {
        RuleKind::Domain => {
            let bare = raw.trim_start_matches("*.").trim_end_matches('.');
            match Host::parse(bare) {
                Ok(host) => Ok(host.to_string()),
                Err(e) => Err(format!("invalid domain: {e}")),
            }
        }
        RuleKind::Keyword => {
            if raw.chars().count() < 3 {
                return Err("keyword must be at least 3 characters".into());
            }
            Ok(raw.to_lowercase())
        }
        RuleKind::UrlPrefix => Ok(parse_target(raw)?.location),
    }
}

fn matches(rule: &Rule, target: &Target) -> bool {
    match rule.kind {
        RuleKind::Domain => target
            .host
            .strip_suffix(rule.pattern.as_str())
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.')),
        RuleKind::Keyword => std::iter::once(&target.url)
            .chain(&target.aliases)
            .any(|text| text.contains(&rule.pattern)),
        RuleKind::UrlPrefix => target
            .location
            .strip_prefix(rule.pattern.as_str())
            .is_some_and(|rest| {
                rest.is_empty() || rule.pattern.ends_with('/') || rest.starts_with(['/', '?'])
            }),
    }
}

/// Priority: allow rule, then allowlist mode, then block rule, then default allow.
pub fn decide<'a>(target: &Target, rules: &'a [Rule], policy: &Policy) -> Verdict<'a> {
    let allow = rules
        .iter()
        .find(|r| r.action == Action::Allow && matches(r, target));
    if let Some(rule) = allow {
        return Verdict {
            allowed: true,
            reason: Reason::AllowRule,
            rule: Some(rule),
        };
    }
    if policy.mode == Mode::Allowlist {
        return Verdict {
            allowed: false,
            reason: Reason::NotInAllowlist,
            rule: None,
        };
    }
    let block = rules.iter().find(|r| {
        r.action == Action::Block
            && r.category_id
                .is_none_or(|c| policy.blocked_categories.contains(&c))
            && matches(r, target)
    });
    match block {
        Some(rule) => Verdict {
            allowed: false,
            reason: Reason::BlockRule,
            rule: Some(rule),
        },
        None => Verdict {
            allowed: true,
            reason: Reason::Default,
            rule: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(kind: RuleKind, pattern: &str, action: Action, category_id: Option<i64>) -> Rule {
        let pattern = normalize_pattern(kind, pattern).unwrap();
        Rule {
            id: 1,
            kind,
            pattern,
            action,
            category_id,
        }
    }

    fn policy(mode: Mode, categories: &[i64]) -> Policy {
        Policy {
            mode,
            blocked_categories: categories.iter().copied().collect(),
        }
    }

    fn allowed(url: &str, rules: &[Rule], policy: &Policy) -> bool {
        decide(&parse_target(url).unwrap(), rules, policy).allowed
    }

    #[test]
    fn domain_rule_covers_subdomains_but_not_lookalikes() {
        let rules = [rule(RuleKind::Domain, "Example.com", Action::Block, None)];
        let p = policy(Mode::Blocklist, &[]);
        assert!(!allowed("https://example.com/", &rules, &p));
        assert!(!allowed("http://WWW.EXAMPLE.COM./x", &rules, &p));
        assert!(!allowed("http://user@example.com:8080/", &rules, &p));
        assert!(allowed("https://notexample.com/", &rules, &p));
        assert!(allowed("https://example.com.evil.test/", &rules, &p));
    }

    #[test]
    fn cyrillic_domains_match_their_punycode_form() {
        let rules = [rule(RuleKind::Domain, "приклад.укр", Action::Block, None)];
        let p = policy(Mode::Blocklist, &[]);
        assert!(!allowed("http://приклад.укр/", &rules, &p));
        assert!(rules[0].pattern.starts_with("xn--"));
        assert!(!allowed(
            &format!("http://{}/", rules[0].pattern),
            &rules,
            &p
        ));
    }

    #[test]
    fn keyword_sees_through_percent_encoding() {
        let rules = [rule(RuleKind::Keyword, "казино", Action::Block, None)];
        let p = policy(Mode::Blocklist, &[]);
        assert!(!allowed(
            "http://a.test/%D0%9A%D0%B0%D0%B7%D0%B8%D0%BD%D0%BE",
            &rules,
            &p
        ));
        assert!(!allowed("http://a.test/?q=КАЗИНО", &rules, &p));
    }

    #[test]
    fn keyword_matches_cyrillic_domain_names() {
        let rules = [rule(RuleKind::Keyword, "казино", Action::Block, None)];
        let p = policy(Mode::Blocklist, &[]);
        assert!(!allowed("https://супер-казино.укр/", &rules, &p));
    }

    #[test]
    fn keyword_with_spaces_matches_search_queries() {
        let rules = [rule(
            RuleKind::Keyword,
            "online casino",
            Action::Block,
            None,
        )];
        let p = policy(Mode::Blocklist, &[]);
        assert!(!allowed("http://search.test/?q=online+casino", &rules, &p));
        assert!(!allowed(
            "http://search.test/?q=online%20casino",
            &rules,
            &p
        ));
        let plus = [rule(RuleKind::Keyword, "c++ cheats", Action::Block, None)];
        assert!(!allowed("http://search.test/?q=c%2B%2B+cheats", &plus, &p));
    }

    #[test]
    fn url_prefix_respects_segment_boundaries() {
        let rules = [rule(
            RuleKind::UrlPrefix,
            "https://a.test/games",
            Action::Block,
            None,
        )];
        let p = policy(Mode::Blocklist, &[]);
        assert!(!allowed("http://a.test/games/chess", &rules, &p));
        assert!(!allowed("https://a.test/games?x=1", &rules, &p));
        assert!(allowed("https://a.test/gamestop", &rules, &p));
    }

    #[test]
    fn category_rule_applies_only_to_groups_blocking_it() {
        let rules = [rule(
            RuleKind::Domain,
            "social.test",
            Action::Block,
            Some(7),
        )];
        assert!(!allowed(
            "social.test",
            &rules,
            &policy(Mode::Blocklist, &[7])
        ));
        assert!(allowed(
            "social.test",
            &rules,
            &policy(Mode::Blocklist, &[8])
        ));
    }

    #[test]
    fn allow_rule_wins_and_allowlist_blocks_the_rest() {
        let rules = [
            rule(RuleKind::Domain, "a.test", Action::Block, None),
            rule(RuleKind::Domain, "edu.a.test", Action::Allow, None),
        ];
        let open = policy(Mode::Blocklist, &[]);
        let closed = policy(Mode::Allowlist, &[]);
        assert!(allowed("edu.a.test", &rules, &open));
        assert!(!allowed("a.test", &rules, &open));
        assert!(!allowed("other.test", &rules, &closed));
        assert!(allowed("edu.a.test", &rules, &closed));
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse_target("ftp://a.test/").is_err());
        assert!(parse_target("http://").is_err());
        assert!(normalize_pattern(RuleKind::Domain, "bad domain").is_err());
        assert!(normalize_pattern(RuleKind::Keyword, "ab").is_err());
    }
}
