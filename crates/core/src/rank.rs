use crate::Hit;

pub fn normalize_url(url: &str) -> String {
    if let Ok(mut parsed) = url::Url::parse(url) {
        parsed.set_fragment(None);
        let mut query: Vec<(String, String)> = parsed
            .query_pairs()
            .filter(|(key, _)| !key.starts_with("utm_") && key != "fbclid" && key != "ref")
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect();
        query.sort();
        parsed.set_query(None);
        let path = parsed.path().trim_end_matches('/').to_lowercase();
        let host = parsed
            .host_str()
            .unwrap_or("")
            .trim_start_matches("www.")
            .to_lowercase();
        let query = if query.is_empty() {
            String::new()
        } else {
            format!(
                "?{}",
                url::form_urlencoded::Serializer::new(String::new())
                    .extend_pairs(query)
                    .finish()
            )
        };
        return format!("{host}{path}{query}");
    }
    url.trim().to_lowercase()
}

pub fn rank(mut hits: Vec<Hit>, query: &str) -> Vec<Hit> {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(|t| t.to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    let corpus: Vec<Vec<String>> = hits
        .iter()
        .map(|h| {
            format!("{} {}", h.title, h.snippet)
                .split_whitespace()
                .map(|s| s.to_lowercase())
                .collect()
        })
        .collect();
    let avg_len =
        (corpus.iter().map(Vec::len).sum::<usize>() as f64 / corpus.len().max(1) as f64).max(1.0);
    let n = corpus.len() as f64;
    for (i, hit) in hits.iter_mut().enumerate() {
        let doc = &corpus[i];
        hit.score = terms
            .iter()
            .map(|term| {
                let tf = doc.iter().filter(|word| word.contains(term)).count() as f64;
                let df = corpus
                    .iter()
                    .filter(|doc| doc.iter().any(|word| word.contains(term)))
                    .count() as f64;
                let idf = (1.0 + (n - df + 0.5) / (df + 0.5)).ln();
                let length = doc.len() as f64;
                let boost = if hit.title.to_lowercase().contains(term) {
                    1.5
                } else {
                    1.0
                };
                idf * tf * 2.2 / (tf + 1.2 * (0.25 + 0.75 * length / avg_len)) * boost
            })
            .sum();
    }
    hits.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.title.cmp(&b.title))
    });
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_url_ignores_tracking_and_fragment() {
        assert_eq!(
            normalize_url("https://www.example.org/Path/?utm_source=x#top"),
            normalize_url("https://example.org/path")
        );
    }
    #[test]
    fn canonical_url_keeps_identity_parameters() {
        assert_ne!(
            normalize_url("https://en.wikipedia.org/?curid=123"),
            normalize_url("https://en.wikipedia.org/?curid=456")
        );
        assert_ne!(
            normalize_url("https://news.ycombinator.com/item?id=1"),
            normalize_url("https://news.ycombinator.com/item?id=2")
        );
    }
    #[test]
    fn ranking_prefers_relevant_title() {
        let hits = vec![
            Hit {
                title: "Other".into(),
                url: "a".into(),
                snippet: "Misc".into(),
                source: "x".into(),
                score: 0.0,
            },
            Hit {
                title: "Rust language".into(),
                url: "b".into(),
                snippet: "Programming".into(),
                source: "x".into(),
                score: 0.0,
            },
        ];
        assert_eq!(rank(hits, "rust")[0].title, "Rust language");
    }
}
