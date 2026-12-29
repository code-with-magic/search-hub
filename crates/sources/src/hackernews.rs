use search_hub_core::Hit;
use serde_json::Value;

pub(crate) fn parse(value: &Value, id: &str) -> Vec<Hit> {
    value
        .get("hits")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let title = v
                .get("title")
                .or_else(|| v.get("story_title"))?
                .as_str()?
                .to_string();
            let object_id = v.get("objectID")?.as_str()?;
            let url = v
                .get("url")
                .or_else(|| v.get("story_url"))
                .and_then(Value::as_str)
                .filter(|s| s.starts_with("https://") || s.starts_with("http://"))
                .map(str::to_string)
                .unwrap_or_else(|| format!("https://news.ycombinator.com/item?id={object_id}"));
            Some(Hit {
                title,
                url,
                snippet: format!(
                    "Hacker News · {} points",
                    v.get("points").and_then(Value::as_i64).unwrap_or(0)
                ),
                source: id.into(),
                score: 0.0,
            })
        })
        .collect()
}
