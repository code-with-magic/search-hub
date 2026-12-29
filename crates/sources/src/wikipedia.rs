use super::strip_tags;
use search_hub_core::Hit;
use serde_json::Value;

pub(crate) fn parse(value: &Value, id: &str) -> Vec<Hit> {
    value
        .pointer("/query/search")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let title = v.get("title")?.as_str()?.to_string();
            let pageid = v.get("pageid")?.as_i64()?;
            Some(Hit {
                title,
                url: format!("https://en.wikipedia.org/?curid={pageid}"),
                snippet: strip_tags(v.get("snippet").and_then(Value::as_str).unwrap_or("")),
                source: id.into(),
                score: 0.0,
            })
        })
        .collect()
}
