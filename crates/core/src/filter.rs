use crate::{Hit, normalize_url};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterConfig {
    pub exclude_terms: Vec<String>,
    pub exclude_domains: Vec<String>,
    pub dedupe_titles: bool,
    pub title_similarity: f64,
}

impl Default for FilterConfig {
    fn default() -> Self {
        Self {
            exclude_terms: Vec::new(),
            exclude_domains: Vec::new(),
            dedupe_titles: true,
            title_similarity: 0.84,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FilterStats {
    pub fetched: usize,
    pub excluded: usize,
    pub url_duplicates: usize,
    pub title_duplicates: usize,
    pub agent_removed: usize,
    pub kept: usize,
}

pub fn apply(hits: Vec<Hit>, config: &FilterConfig) -> (Vec<Hit>, FilterStats) {
    let mut stats = FilterStats {
        fetched: hits.len(),
        ..FilterStats::default()
    };
    let mut seen_urls = HashSet::new();
    let mut kept: Vec<Hit> = Vec::new();
    for hit in hits {
        let text = format!("{} {}", hit.title, hit.snippet).to_lowercase();
        let host = url::Url::parse(&hit.url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_lowercase))
            .unwrap_or_default();
        if config
            .exclude_terms
            .iter()
            .any(|term| !term.trim().is_empty() && text.contains(&term.trim().to_lowercase()))
            || config.exclude_domains.iter().any(|domain| {
                let domain = domain.trim().trim_start_matches('.');
                let domain = url::Url::parse(&format!("https://{domain}"))
                    .ok()
                    .and_then(|url| url.host_str().map(str::to_owned))
                    .unwrap_or_default();
                !domain.is_empty() && (host == domain || host.ends_with(&format!(".{domain}")))
            })
        {
            stats.excluded += 1;
            continue;
        }
        let normalized_url = normalize_url(&hit.url);
        if seen_urls.contains(&normalized_url) {
            stats.url_duplicates += 1;
            continue;
        }
        if config.dedupe_titles
            && kept.iter().any(|previous| {
                similar_title(&previous.title, &hit.title) >= config.title_similarity
            })
        {
            stats.title_duplicates += 1;
            continue;
        }
        seen_urls.insert(normalized_url);
        kept.push(hit);
    }
    stats.kept = kept.len();
    (kept, stats)
}

fn similar_title(left: &str, right: &str) -> f64 {
    let a = title_terms(left);
    let b = title_terms(right);
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let overlap = a.intersection(&b).count();
    overlap as f64 / a.union(&b).count() as f64
}

fn title_terms(title: &str) -> HashSet<String> {
    let words: HashSet<String> = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    if words.len() >= 3 {
        return words;
    }
    let compact: Vec<char> = title
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    let has_cjk = compact.iter().any(|c| matches!(*c as u32, 0x3400..=0x9fff));
    if has_cjk && compact.len() >= 4 {
        return compact
            .windows(2)
            .map(|pair| pair.iter().collect())
            .collect();
    }
    HashSet::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn hit(title: &str, url: &str) -> Hit {
        Hit {
            title: title.into(),
            url: url.into(),
            snippet: String::new(),
            source: "test".into(),
            score: 1.0,
        }
    }
    #[test]
    fn removes_tracking_duplicates_and_near_identical_titles() {
        let hits = vec![
            hit("The Rust Programming Language", "https://example.org/rust"),
            hit(
                "The Rust Programming Language",
                "https://example.org/rust?utm_source=home",
            ),
            hit(
                "Rust Programming Language: The",
                "https://elsewhere.org/article",
            ),
            hit("Rust Language Book", "https://books.example/book"),
        ];
        let (kept, stats) = apply(hits, &FilterConfig::default());
        assert_eq!(kept.len(), 2);
        assert_eq!(stats.url_duplicates, 1);
        assert_eq!(stats.title_duplicates, 1);
    }
    #[test]
    fn excludes_terms_and_domains_without_matching_subdomains_of_other_hosts() {
        let config = FilterConfig {
            exclude_terms: vec!["advertisement".into()],
            exclude_domains: vec!["example.org".into()],
            ..FilterConfig::default()
        };
        let (kept, stats) = apply(
            vec![
                hit("A useful thing", "https://example.org/1"),
                hit("Advertisement", "https://other.org/2"),
                hit("A useful thing", "https://notexample.org/3"),
            ],
            &config,
        );
        assert_eq!(stats.excluded, 2);
        assert_eq!(kept.len(), 1);
    }
    #[test]
    fn deduplicates_chinese_titles_with_spacing_variants() {
        let (kept, stats) = apply(
            vec![
                hit("Rust语言入门教程", "https://one.org/article"),
                hit("Rust 语言入门教程", "https://two.org/article"),
            ],
            &FilterConfig::default(),
        );
        assert_eq!(kept.len(), 1);
        assert_eq!(stats.title_duplicates, 1);
    }

    #[test]
    fn short_titles_do_not_collapse_distinct_books() {
        let (kept, _) = apply(
            vec![
                hit("Rust Programming", "https://books.org/1"),
                hit("Rust Programming", "https://books.org/2"),
            ],
            &FilterConfig::default(),
        );
        assert_eq!(kept.len(), 2);
    }
    #[test]
    fn discarded_title_does_not_claim_its_url() {
        let (kept, stats) = apply(
            vec![
                hit("Rust language tutorial overview", "https://one.org/first"),
                hit("Rust language tutorial overview", "https://two.org/second"),
                hit("A different subject altogether", "https://two.org/second"),
            ],
            &FilterConfig::default(),
        );
        assert_eq!(kept.len(), 2);
        assert_eq!(stats.title_duplicates, 1);
        assert_eq!(stats.url_duplicates, 0);
    }

    #[test]
    fn excludes_unicode_domain_against_punycode_url() {
        let config = FilterConfig {
            exclude_domains: vec!["例子.中国".into()],
            ..FilterConfig::default()
        };
        let (kept, stats) = apply(vec![hit("Example", "https://例子.中国/article")], &config);
        assert!(kept.is_empty());
        assert_eq!(stats.excluded, 1);
    }
}
