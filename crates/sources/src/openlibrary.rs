use search_hub_core::Hit;
use serde_json::Value;

pub(crate) fn parse(value: &Value, id: &str) -> Vec<Hit> {
    value
        .get("docs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let title = v.get("title")?.as_str()?.to_string();
            let key = v.get("key")?.as_str()?;
            let authors = v
                .get("author_name")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .take(2)
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            Some(Hit {
                title,
                url: format!("https://openlibrary.org{key}"),
                snippet: format!(
                    "{authors} · {}",
                    v.get("first_publish_year")
                        .and_then(Value::as_i64)
                        .map(|y| y.to_string())
                        .unwrap_or_default()
                ),
                source: id.into(),
                score: 0.0,
            })
        })
        .collect()
}
