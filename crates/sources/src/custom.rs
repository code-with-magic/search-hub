use super::strip_tags;
use search_hub_core::Hit;
use serde_json::Value;

pub(crate) fn parse(value: &Value, id: &str) -> Result<Vec<Hit>, String> {
    let results = value
        .get("results")
        .and_then(Value::as_array)
        .ok_or("source response must contain a results array")?;
    Ok(results
        .iter()
        .filter_map(|v| {
            let title = v.get("title")?.as_str()?.to_string();
            let url = v.get("url")?.as_str()?.to_string();
            if !url.starts_with("https://") && !url.starts_with("http://") {
                return None;
            }
            Some(Hit {
                title,
                url,
                snippet: strip_tags(v.get("content").and_then(Value::as_str).unwrap_or("")),
                source: id.into(),
                score: 0.0,
            })
        })
        .collect())
}
