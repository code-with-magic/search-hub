mod custom;
mod hackernews;
mod openlibrary;
mod providers;
mod wikipedia;

use search_hub_core::{Hit, Source};
use serde_json::Value;

pub async fn fetch(
    client: &reqwest::Client,
    source: &Source,
    query: &str,
) -> Result<Vec<Hit>, String> {
    if matches!(source.id.as_str(), "keenable" | "exa" | "tavily" | "brave") {
        return fetch_provider(client, source, query).await;
    }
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
    let response = client
        .get(endpoint)
        .query(&args)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    let value = read_json(response).await?;
    match source.id.as_str() {
        "wikipedia" => Ok(wikipedia::parse(&value, &source.id)),
        "openlibrary" => Ok(openlibrary::parse(&value, &source.id)),
        "hackernews" => Ok(hackernews::parse(&value, &source.id)),
        _ => custom::parse(&value, &source.id),
    }
}

async fn read_json(mut response: reqwest::Response) -> Result<Value, String> {
    const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
            return Err("source response exceeds 2 MiB".into());
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body).map_err(|e| e.to_string())
}

fn key(name: &str) -> Result<String, String> {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("{name} is not configured"))
}

async fn fetch_provider(
    client: &reqwest::Client,
    source: &Source,
    query: &str,
) -> Result<Vec<Hit>, String> {
    let limit = source.max_results;
    let request = match source.id.as_str() {
        "keenable" => {
            if let Ok(api_key) = key("KEENABLE_API_KEY") {
                client.post("https://api.keenable.ai/v1/search")
                    .header("X-API-Key", api_key)
                    .json(&serde_json::json!({"query": query, "max_results": limit}))
            } else {
                client.post("https://api.keenable.ai/v1/search/public")
                    .header("X-Keenable-Title", "Search Hub")
                    .json(&serde_json::json!({"query": query, "max_results": limit}))
            }
        }
        "exa" => client.post("https://api.exa.ai/search")
            .header("x-api-key", key("EXA_API_KEY")?)
            .json(&serde_json::json!({"query": query, "numResults": limit, "contents": {"highlights": true}})),
        "tavily" => client.post("https://api.tavily.com/search")
            .bearer_auth(key("TAVILY_API_KEY")?)
            .json(&serde_json::json!({"query": query, "max_results": limit.min(20), "search_depth": "basic"})),
        "brave" => client.get("https://api.search.brave.com/res/v1/web/search")
            .header("X-Subscription-Token", key("BRAVE_API_KEY")?)
            .query(&[("q", query), ("count", &limit.min(20).to_string())]),
        _ => return Err("unknown provider".into()),
    };
    let response = request
        .send()
        .await
        .map_err(|_| "provider request failed".to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "provider returned HTTP {}",
            response.status().as_u16()
        ));
    }
    providers::parse(&read_json(response).await?, &source.id)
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
