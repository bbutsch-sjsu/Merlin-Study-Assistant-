use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;
use url::Url;

const SOCIAL: &str = include_str!("../../catalog/web/sources/hagezi-social.txt");
const CURATED: &str = include_str!("../../catalog/web/curated-policy.tsv");

#[derive(Clone, Copy, Serialize)]
pub struct Entry {
    pub domain: &'static str,
    pub category: &'static str,
    pub blocked: bool,
}

fn suffixes(host: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(host), |name| {
        name.split_once('.').map(|(_, tail)| tail)
    })
}

fn academic_or_public(host: &str) -> bool {
    let mut labels = host.rsplit('.');
    let Some(top) = labels.next() else {
        return false;
    };
    top == "edu"
        || top == "gov"
        || (top.len() == 2 && matches!(labels.next(), Some("ac" | "edu" | "gov")))
        || host.ends_with(".gouv.fr")
}

pub fn entries() -> &'static [Entry] {
    static ENTRIES: OnceLock<Vec<Entry>> = OnceLock::new();
    ENTRIES.get_or_init(|| {
        let mut curated = BTreeMap::new();
        for row in CURATED.lines().skip(1) {
            let mut fields = row.split('\t');
            let action = fields.next().unwrap();
            let category = fields.next().unwrap();
            for domain in fields.next().unwrap().split_whitespace() {
                // The review contains path-prefix proposals. Never turn one into a whole-site block.
                if !domain.contains('/') {
                    curated.insert(domain, (category, action == "block"));
                }
            }
        }

        let mut decisions = curated.clone();
        for domain in SOCIAL
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
        {
            let decision = suffixes(domain)
                .find_map(|name| curated.get(name).copied())
                .unwrap_or_else(|| {
                    if academic_or_public(domain) {
                        ("Academic or public institution", false)
                    } else {
                        ("Social networks", true)
                    }
                });
            decisions.insert(domain, decision);
        }
        decisions
            .into_iter()
            .map(|(domain, (category, blocked))| Entry {
                domain,
                category,
                blocked,
            })
            .collect()
    })
}

#[cfg(test)]
fn default_blocked(host: &str) -> bool {
    let rows = entries();
    suffixes(host)
        .find_map(|name| {
            rows.binary_search_by(|entry| entry.domain.cmp(name))
                .ok()
                .map(|i| rows[i].blocked)
        })
        .unwrap_or(false)
}

fn compile(overrides: &BTreeMap<String, bool>) -> (Vec<String>, Vec<String>) {
    // A student's choice for a parent also supersedes catalog entries for its children.
    let mut states = BTreeMap::new();
    for row in entries() {
        let blocked = suffixes(row.domain)
            .find_map(|name| overrides.get(name).copied())
            .unwrap_or(row.blocked);
        states.insert(row.domain, blocked);
    }
    for (name, &blocked) in overrides {
        states.insert(name.as_str(), blocked);
    }

    let mut blocks = Vec::new();
    let mut allows = Vec::new();
    for (&host, &blocked) in &states {
        let inherited = suffixes(host)
            .skip(1)
            .find_map(|ancestor| states.get(ancestor).copied())
            .unwrap_or(false);
        // Unlisted sites are allowed. Send only changes from the nearest parent.
        if blocked != inherited {
            if blocked { &mut blocks } else { &mut allows }.push(host.to_owned());
        }
    }
    (blocks, allows)
}

fn defaults() -> &'static (Vec<String>, Vec<String>) {
    static DEFAULTS: OnceLock<(Vec<String>, Vec<String>)> = OnceLock::new();
    DEFAULTS.get_or_init(|| compile(&BTreeMap::new()))
}

pub fn effective_domains(overrides: &BTreeMap<String, bool>) -> (Vec<String>, Vec<String>) {
    if overrides.is_empty() {
        defaults().clone()
    } else {
        compile(overrides)
    }
}

// A whole-site choice may be pasted as a link. Preserve the host's label boundary and IDNA
// representation used by URL.hostname in the add-on, including the brackets on IPv6 literals.
pub fn domain(input: &str) -> Option<String> {
    let text = input.trim();
    if text.is_empty() || text.contains(char::is_whitespace) || text.contains('\\') {
        return None;
    }
    let (url, authority) = if let Some((_, rest)) = text.split_once("://") {
        (Url::parse(text).ok()?, rest)
    } else {
        (Url::parse(&format!("https://{text}")).ok()?, text)
    };
    if authority.starts_with(['/', '?', '#'])
        || !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let host = url.host_str()?;
    let host = host.strip_suffix('.').unwrap_or(host);
    if matches!(url.host(), Some(url::Host::Domain(_)))
        && (host.len() > 253
            || host.split('.').any(|label| {
                label.is_empty()
                    || label.len() > 63
                    || label.starts_with('-')
                    || label.ends_with('-')
                    || !label
                        .bytes()
                        .all(|ch| ch.is_ascii_alphanumeric() || ch == b'-')
            }))
    {
        return None;
    }
    Some(host.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_social_snapshot_and_curated_decisions() {
        let rows = entries();
        assert_eq!(rows.len(), 8554);
        assert_eq!(rows.iter().filter(|row| row.blocked).count(), 8320);
        let pinned: Vec<_> = SOCIAL
            .lines()
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
            .collect();
        assert_eq!(pinned.len(), 8327);
        assert!(
            pinned
                .iter()
                .all(|host| rows.binary_search_by(|row| row.domain.cmp(host)).is_ok())
        );
        for host in [
            "m.tiktok.com",
            "twitch.tv",
            "instagram.com",
            "poki.com",
            "store.steampowered.com",
        ] {
            assert!(default_blocked(host), "{host}");
        }
        for host in [
            "peertube.mit.edu",
            "social.student.uibk.ac.at",
            "www.youtube.com",
            "old.reddit.com",
            "redditstatic.com",
            "unknown.example",
            "dev.epicgames.com",
        ] {
            assert!(!default_blocked(host), "{host}");
        }
        assert!(rows.iter().all(|row| !row.domain.contains('/')));
    }

    #[test]
    fn user_overrides_subsume_catalog_and_allow_more_specific_exceptions() {
        let overrides = BTreeMap::from([
            ("steampowered.com".to_owned(), false),
            ("youtube.com".to_owned(), true),
            ("course.youtube.com".to_owned(), false),
            ("games.course.youtube.com".to_owned(), true),
        ]);
        let (blocked, allowed) = effective_domains(&overrides);
        assert!(!blocked.iter().any(|s| s == "store.steampowered.com"));
        assert!(blocked.iter().any(|s| s == "youtube.com"));
        assert!(allowed.iter().any(|s| s == "course.youtube.com"));
        assert!(blocked.iter().any(|s| s == "games.course.youtube.com"));
        assert!(!allowed.iter().any(|s| s == "music.youtube.com"));
    }

    #[test]
    fn normalizes_pasted_hosts_for_browser_rules() {
        assert_eq!(
            domain(" https://WWW.Example.org.:443/a?b#c ").as_deref(),
            Some("www.example.org")
        );
        assert_eq!(
            domain("BÜCHER.example/course").as_deref(),
            Some("xn--bcher-kva.example")
        );
        assert_eq!(domain("http://[::1]:8000/").as_deref(), Some("[::1]"));
        for bad in [
            "ftp://host.test",
            "name@domain.test",
            "*.test",
            ".example.org",
            "http:///bad",
            "foo..com",
            "two words",
        ] {
            assert_eq!(domain(bad), None, "{bad}");
        }
    }
}
