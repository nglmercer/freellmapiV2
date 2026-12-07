//! Automatic cross-source conflict detection.
//!
//! Detection only queues evidence for human review. It never edits the value,
//! suppresses the conflicting observations, picks a winner outside the normal
//! resolver, or overwrites a reviewed matched/rejected decision.

use super::metrics;
use super::types::MetricValue;
use chrono::Utc;
use rusqlite::{params, Connection};
use std::collections::HashMap;

#[derive(Debug)]
struct EvidenceRow {
    source: String,
    source_model_id: String,
    value: MetricValue,
    effective: bool,
}

fn values_conflict(
    metric: &str,
    left: &MetricValue,
    right: &MetricValue,
    tolerance_percent: u64,
) -> bool {
    let differs = match (left, right) {
        (MetricValue::Number(a), MetricValue::Number(b)) => {
            if a == b {
                false
            } else {
                let tolerance = a.abs().max(b.abs()) * (tolerance_percent as f64 / 100.0);
                (a - b).abs() > tolerance
            }
        }
        _ => left != right,
    };
    differs && metrics::definition(metric).is_some_and(|d| d.cross_source_comparable)
}

/// Scan enabled matched evidence and queue losing conflicting identities as
/// ambiguous. Numeric equality uses `tolerance_percent`; booleans, text and
/// JSON require exact equality. Returns newly queued identities.
pub fn detect_conflicts(conn: &Connection, tolerance_percent: u64) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare(
        "SELECT o.source,o.source_model_id,o.target_key,o.scope,o.metric,o.value_json,
                e.observation_id IS NOT NULL
         FROM model_metadata_observations o
         JOIN metadata_sources s ON s.id=o.source
         LEFT JOIN model_metadata_effective e ON e.target_key=o.target_key AND e.metric=o.metric AND e.observation_id=o.id
         WHERE s.enabled=1 AND o.target_key!='' AND o.match_status='matched'
         ORDER BY o.target_key,o.scope,o.metric,o.id",
    )?;
    let rows = stmt
        .query_map([], |r| {
            let value_json: String = r.get(5)?;
            Ok((
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                EvidenceRow {
                    source: r.get(0)?,
                    source_model_id: r.get(1)?,
                    value: serde_json::from_str(&value_json)
                        .map_err(|_| rusqlite::Error::InvalidQuery)?,
                    effective: r.get(6)?,
                },
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut groups: HashMap<(String, String, String), Vec<EvidenceRow>> = HashMap::new();
    for (target, scope, metric, row) in rows {
        groups.entry((target, scope, metric)).or_default().push(row);
    }

    let now = Utc::now().to_rfc3339();
    let mut queued = 0;
    for ((target, _scope, metric), evidence) in groups {
        if evidence.len() < 2
            || !metrics::definition(&metric).is_some_and(|d| d.cross_source_comparable)
        {
            continue;
        }
        let Some(reference) = evidence
            .iter()
            .find(|row| row.effective)
            .or_else(|| evidence.first())
        else {
            continue;
        };
        for row in evidence.iter().filter(|row| {
            row.source != reference.source
                && values_conflict(&metric, &row.value, &reference.value, tolerance_percent)
        }) {
            let reason = format!(
                "Automatic conflict detection: {metric} on {target} differs from enabled source '{}' evidence",
                reference.source
            );
            let inserted = conn.execute(
                "INSERT OR IGNORE INTO metadata_match_decisions(source,source_model_id,decision,canonical_model_id,reason,updated_at)
                 VALUES(?1,?2,'ambiguous',NULL,?3,?4)",
                params![row.source, row.source_model_id, reason, now],
            )?;
            if inserted == 0 {
                continue;
            }
            conn.execute(
                "INSERT INTO metadata_match_audit(source,source_model_id,decision,previous_canonical_id,canonical_model_id,reason,created_at)
                 VALUES(?1,?2,'ambiguous',NULL,NULL,?3,?4)",
                params![row.source, row.source_model_id, reason, now],
            )?;
            queued += 1;
        }
    }
    Ok(queued)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_tolerance_only_applies_to_numbers() {
        assert!(!values_conflict(
            "price.input",
            &MetricValue::Number(100.0),
            &MetricValue::Number(101.0),
            1
        ));
        assert!(values_conflict(
            "price.input",
            &MetricValue::Number(100.0),
            &MetricValue::Number(101.1),
            1
        ));
        assert!(values_conflict(
            "capability.tools",
            &MetricValue::Boolean(false),
            &MetricValue::Boolean(true),
            100
        ));
    }
}
