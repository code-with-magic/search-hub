mod custom;
mod hackernews;
mod openlibrary;
mod wikipedia;

use search_hub_core::{Hit, Source};
use serde_json::Value;

pub async fn fetch(
    client: &reqwest::Client,
    source: &Source,
    query: &str,
) -> Result<Vec<Hit>, String> {
    let limit = source.max_results.to_string();
    let (endpoint, args): (&str, Vec<(&str, &str)>) = match source.id.as_str() {
        "wikipedia" => (
            "https://en.wikipedia.org/w/api.php",
            vec![
                ("action", "query"),
                ("list", "search"),
                ("srsearch", query),
                ("srlimit", &limit),
                ("format", "json"),
            ],
        ),
        "openlibrary" => (
            "https://openlibrary.org/search.json",
            vec![
                ("q", query),
                ("limit", &limit),
                ("fields", "key,title,author_name,first_publish_year"),
            ],
        ),
        "hackernews" => (
            "https://hn.algolia.com/api/v1/search",
            vec![("query", query), ("hitsPerPage", &limit)],
        ),
        _ if !source.endpoint.is_empty() => {
            (&source.endpoint, vec![("q", query), ("format", "json")])
        }
        _ => return Err("unknown source".into()),
    };
    let mut response = client
        .get(endpoint)
        .query(&args)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
            return Err("source response exceeds 2 MiB".into());
        }
        body.extend_from_slice(&chunk);
    }
    let value: Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    match source.id.as_str() {
        "wikipedia" => Ok(wikipedia::parse(&value, &source.id)),
        "openlibrary" => Ok(openlibrary::parse(&value, &source.id)),
        "hackernews" => Ok(hackernews::parse(&value, &source.id)),
        _ => custom::parse(&value, &source.id),
    }
}

fn strip_tags(input: &str) -> String {
    let mut output = String::new();
    let mut tag = false;
    for ch in input.chars() {
        if ch == '<' {
            tag = true;
        } else if ch == '>' {
            tag = false;
        } else if !tag {
            output.push(ch);
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removes_html_tags() {
        assert_eq!(strip_tags("Hello <span>world</span>"), "Hello world");
    }
    #[test]
    fn rejects_custom_response_without_results() {
        assert!(
            custom::parse(&serde_json::json!({"error": "not found"}), "custom-1")
                .unwrap_err()
                .contains("results array")
        );
    }

    #[test]
    fn parses_custom_json() {
        let data = serde_json::json!({"results": [{"title":"One", "url":"https://example.org/a", "content":"A <b>result</b>"}, {"title":"Bad", "url":"javascript:alert(1)"}]});
        let hits = custom::parse(&data, "custom-1");
        assert_eq!(hits.unwrap().len(), 1);
        assert_eq!(
            custom::parse(&data, "custom-1").unwrap()[0].snippet,
            "A result"
        );
    }
}
