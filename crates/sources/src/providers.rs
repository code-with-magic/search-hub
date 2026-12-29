use search_hub_core::Hit;
use serde_json::Value;

pub(super) fn parse(value: &Value, id: &str) -> Result<Vec<Hit>, String> {
    let results = match id {
        "brave" if value.get("query").is_some() && value.get("web").is_none_or(Value::is_null) => {
            return Ok(Vec::new());
        }
        "brave" => value.pointer("/web/results"),
        _ => value.get("results"),
    };
    let results = results
        .and_then(Value::as_array)
        .ok_or("provider response must contain a results array")?;
    Ok(results
        .iter()
        .filter_map(|item| {
            let title = item.get("title")?.as_str()?.to_owned();
            let url = item.get("url")?.as_str()?;
            if !matches!(url::Url::parse(url), Ok(url) if matches!(url.scheme(), "http" | "https") && url.host_str().is_some()) {
                return None;
            }
            let snippet = match id {
                "brave" => item.get("description").and_then(Value::as_str),
                "keenable" => item.get("snippet").and_then(Value::as_str),
                "exa" => item
                    .get("highlights")
                    .and_then(Value::as_array)
                    .and_then(|parts| parts.first())
                    .and_then(Value::as_str)
                    .or_else(|| item.get("summary").and_then(Value::as_str)),
                "tavily" => item.get("content").and_then(Value::as_str),
                _ => None,
            };
            Some(Hit {
                title,
                url: url.into(),
                snippet: super::strip_tags(snippet.unwrap_or("")),
                source: id.into(),
                score: 0.0,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maps_provider_shapes_and_rejects_invalid_data() {
        for (id, response, expected) in [
            (
                "keenable",
                json!({"results":[{"title":"K","url":"https://example.com/k","snippet":"<b>K</b>"}]}),
                "K",
            ),
            (
                "exa",
                json!({"results":[{"title":"E","url":"https://example.com/e","highlights":["Excerpt"]}]}),
                "Excerpt",
            ),
            (
                "tavily",
                json!({"results":[{"title":"T","url":"https://example.com/t","content":"Content"}]}),
                "Content",
            ),
            (
                "brave",
                json!({"web":{"results":[{"title":"B","url":"https://example.com/b","description":"Description"}]}}),
                "Description",
            ),
        ] {
            let hits = parse(&response, id).unwrap();
            assert_eq!(hits.len(), 1, "{id}");
            assert_eq!(hits[0].snippet, expected, "{id}");
            assert_eq!(hits[0].source, id);
            assert!(parse(&json!({"error":"invalid key"}), id).is_err());
        }
        assert!(
            parse(&json!({"query": {"original": "nothing"}}), "brave")
                .unwrap()
                .is_empty()
        );
        assert!(
            parse(
                &json!({"query": {"original": "nothing"}, "web": null}),
                "brave"
            )
            .unwrap()
            .is_empty()
        );
        assert!(
            parse(&json!({"web": {"results": []}}), "brave")
                .unwrap()
                .is_empty()
        );
        assert!(parse(&json!({"web": {}}), "brave").is_err());
        assert!(
            parse(
                &json!({"results":[{"title":"Bad","url":"javascript:alert(1)"}]}),
                "exa"
            )
            .unwrap()
            .is_empty()
        );
    }
}
