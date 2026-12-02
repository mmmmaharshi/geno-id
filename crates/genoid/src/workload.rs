//! Workload inference: trace events to field roles and weights.

#[derive(Debug, Clone, PartialEq)]
/// How a field is queried.
pub enum WorkloadRole {
    /// Range-scanned field; leads the key.
    Partition,
    /// Neither ranged nor point-queried; fills the middle.
    Cluster,
    /// Point-queried field.
    Lookup,
}

#[derive(Debug, Clone)]
/// One observed query.
pub struct TraceEvent {
    /// Either `read` or `write`.
    pub op: String,
    /// Either `point`, `range`, or `scan`.
    pub kind: String,
    /// Field name to matched value.
    pub filters: Vec<(String, u64)>,
}

#[derive(Debug, Clone)]
/// Inferred role of one schema field.
pub struct FieldProfile {
    /// Field name.
    pub name: String,
    /// Inferred role.
    pub role: WorkloadRole,
}

#[derive(Debug, Clone)]
/// Inferred workload shape.
pub struct WorkloadProfile {
    /// Counted read events.
    pub read_weight: usize,
    /// Counted write events.
    pub write_weight: usize,
    /// One profile per schema field.
    pub fields: Vec<FieldProfile>,
}

#[derive(Debug, Clone)]
/// Workload inference result: profile plus per-field statistics.
pub struct InferredWorkload {
    /// Inferred roles and read/write counts.
    pub profile: WorkloadProfile,
    /// Per-field access counts.
    pub weights: std::collections::HashMap<String, usize>,
    /// Distinct values observed per field.
    pub cardinalities: std::collections::HashMap<String, usize>,
}

/// Infer roles from a trace: range-queried fields become partitions, point-queried ones lookups, the rest clusters; rejects empty or off-schema traces.
pub fn infer_workload(trace: &[TraceEvent], schema: &[String]) -> Result<InferredWorkload, String> {
    if trace.is_empty() {
        return Err("workload trace must be a non-empty array".into());
    }
    let schema_set: std::collections::HashSet<&String> = schema.iter().collect();
    let mut reads = 0usize;
    let mut writes = 0usize;
    let mut pointed: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut ranged: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut distinct: std::collections::HashMap<String, std::collections::HashSet<u64>> =
        std::collections::HashMap::new();
    let mut weights: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for ev in trace {
        if ev.op == "read" {
            reads += 1;
        } else if ev.op == "write" {
            writes += 1;
        }
        for (k, v) in &ev.filters {
            if !schema_set.contains(k) {
                return Err(format!("workload field {} is not present in the schema", k));
            }
            distinct.entry(k.clone()).or_default().insert(*v);
            *weights.entry(k.clone()).or_insert(0) += 1;
            if ev.kind == "range" {
                ranged.insert(k.clone());
            } else if ev.kind == "point" {
                pointed.insert(k.clone());
            }
        }
    }
    if reads + writes == 0 {
        return Err("workload trace must be a non-empty array".into());
    }
    let mut fields = Vec::new();
    for name in schema {
        let role = if ranged.contains(name) {
            WorkloadRole::Partition
        } else if pointed.contains(name) {
            WorkloadRole::Lookup
        } else {
            WorkloadRole::Cluster
        };
        fields.push(FieldProfile {
            name: name.clone(),
            role,
        });
    }
    let mut cardinalities = std::collections::HashMap::new();
    for name in schema {
        let c = distinct.get(name).map(|s| s.len()).unwrap_or(1);
        cardinalities.insert(name.clone(), c.max(1));
        weights.entry(name.clone()).or_insert(0);
    }
    Ok(InferredWorkload {
        profile: WorkloadProfile {
            read_weight: reads,
            write_weight: writes,
            fields,
        },
        weights,
        cardinalities,
    })
}

#[cfg(test)]
mod workload_tests {
    use super::*;
    #[test]
    fn workload_roles() {
        let schema = vec![
            "tenant".to_string(),
            "region".to_string(),
            "other".to_string(),
        ];
        let trace = vec![
            TraceEvent {
                op: "read".into(),
                kind: "point".into(),
                filters: vec![("tenant".into(), 3)],
            },
            TraceEvent {
                op: "read".into(),
                kind: "range".into(),
                filters: vec![("region".into(), 1)],
            },
            TraceEvent {
                op: "write".into(),
                kind: "scan".into(),
                filters: vec![],
            },
        ];
        let w = infer_workload(&trace, &schema).unwrap();
        assert_eq!(w.profile.read_weight, 2);
        assert_eq!(w.profile.write_weight, 1);
        let role = |n: &str| {
            w.profile
                .fields
                .iter()
                .find(|f| f.name == n)
                .unwrap()
                .role
                .clone()
        };
        assert_eq!(role("tenant"), WorkloadRole::Lookup);
        assert_eq!(role("region"), WorkloadRole::Partition);
        assert_eq!(role("other"), WorkloadRole::Cluster);
        assert_eq!(w.cardinalities["tenant"], 1);
        assert!(infer_workload(&[], &schema).is_err());
    }
    #[test]
    fn workload_rejects_unknown() {
        let schema = vec!["a".to_string()];
        let trace = vec![TraceEvent {
            op: "read".into(),
            kind: "point".into(),
            filters: vec![("zzz".into(), 1)],
        }];
        assert!(infer_workload(&trace, &schema).is_err());
    }
}
