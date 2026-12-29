//! Read-only, reviewed Model Index projection. Never pass route IDs through
//! canonical matching or use third-party observations as local telemetry.
use rusqlite::Connection;
use serde_json::{json, Value};
use std::sync::LazyLock;

static INDEX: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../public-index/data/remakelive.json"
    )))
    .expect("validated Model Index projection")
});

pub fn enabled(conn: &Connection) -> rusqlite::Result<bool> {
    if !super::sources::using_bundled_index() {
        return Ok(false);
    }
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM metadata_sources WHERE id='public-index' AND enabled=1)",
        [],
        |r| r.get(0),
    )
}

fn deployment(platform: &str, model: &str) -> Option<&'static Value> {
    INDEX["routes"].get(platform)?.get(model)
}

pub fn evidence(platform: &str, model: &str) -> Option<Value> {
    let row = deployment(platform, model)?;
    let evaluations = row["modelRef"]
        .as_str()
        .and_then(|key| INDEX["evaluations"].get(key));
    Some(json!({"meta":INDEX["meta"],"deployment":row,"evaluations":evaluations}))
}

/// Safety caps only. A catalog observation cannot enable a route, establish
/// the account's tier, override live limits or satisfy unknown-context policy.
pub fn caps(platform: &str, model: &str) -> Option<&'static Value> {
    let row = deployment(platform, model)?;
    (row["status"] != "deprecated"
        && row["seed"] != true
        && (row["context"].is_u64() || row["maxOutput"].is_u64()))
    .then_some(row)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_only_the_identical_deployment_and_keep_evaluations_separate() {
        let id = "anthropic/claude-haiku-5.5";
        let evidence = evidence("openrouter", id).unwrap();
        assert_eq!(evidence["deployment"]["probe"]["n"], 51);
        assert_eq!(evidence["evaluations"].as_array().unwrap().len(), 3);
        assert!(deployment("openrouter", &format!("{id}:free")).is_none());
        assert!(deployment("openrouter", &id.to_uppercase()).is_none());
        assert!(deployment("custom-1", id).is_none());
        assert!(deployment("kilo", id).is_none_or(|row| row["probe"].is_null()));
        assert!(caps("google", "gemini-2.5-pro").is_none());
        assert!(caps("groq", "deepseek-r1-distill-llama-70b").is_none());
    }
}
