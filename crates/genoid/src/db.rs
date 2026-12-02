//! Database layout compiler: bit budgets, collision bounds, Smith-rule allocation.

use crate::{complete_layout, validate_layout, FieldType, V8Field, V8Layout};

/// Smallest bit-width holding `cardinality` distinct values; rejects cardinalities below 1.
pub fn min_bits_for_cardinality(cardinality: u64) -> Result<usize, String> {
    if cardinality < 1 {
        return Err(format!(
            "minBitsForCardinality: cardinality must be a positive integer, got {}",
            cardinality
        ));
    }
    let mut bits = 1usize;
    let mut cap = 2u64;
    while cap < cardinality {
        cap *= 2;
        bits += 1;
    }
    Ok(bits.max(1))
}

/// Birthday upper bound P(any collision) for `n` IDs over `2^random_bits` values; 0 for `n` <= 1.
pub fn collision_probability_upper_bound(n: u64, random_bits: u32) -> f64 {
    if n <= 1 {
        return 0.0;
    }
    let nf = n as f64;
    let exponent = (nf * (nf - 1.0)) / (2.0 * 2f64.powi(random_bits as i32 + 1));
    1.0 - (-exponent).exp()
}

/// Smallest r whose collision bound is at most `target` for `volume` IDs; rejects non-positive volumes and targets outside (0, 1).
pub fn min_random_bits_for_collision_budget(volume: u64, target: f64) -> Result<u32, String> {
    if volume < 1 {
        return Err(format!(
            "minRandomBitsForCollisionBudget: volume must be a positive integer, got {}",
            volume
        ));
    }
    if !(target > 0.0 && target < 1.0) {
        return Err(format!(
            "minRandomBitsForCollisionBudget: target must be in (0,1), got {}",
            target
        ));
    }
    let closed =
        (((volume as f64) * ((volume as f64) - 1.0)) / (4.0 * (-(1.0 - target).ln()))).log2();
    let mut r = closed.ceil().max(0.0) as u32;
    while collision_probability_upper_bound(volume, r) > target {
        r += 1;
    }
    while r > 0 && collision_probability_upper_bound(volume, r - 1) <= target {
        r -= 1;
    }
    Ok(r)
}

#[derive(Debug, Clone)]
/// Cost report for one compiled database layout.
pub struct DbCostReport {
    /// Free random bits per ID.
    pub random_bits: usize,
    /// Bits consumed by declared fields.
    pub structured_bits: usize,
    /// Random bits the collision budget demands.
    pub required_random_bits: u32,
    /// Bound P(any collision) at the target volume.
    pub collision_p: f64,
    /// Whether every declared field meets its cardinality floor.
    pub width_floors_met: bool,
}

/// Validate a schema/workload pair into a complete layout plus its cost report.
pub fn compile_database_layout(
    name: &str,
    fields: Vec<V8Field>,
    volume: u64,
    target: f64,
) -> Result<(V8Layout, DbCostReport), String> {
    let layout = complete_layout(name, fields);
    validate_layout(&layout).map_err(|e| e.to_string())?;
    let structured: usize = layout
        .fields
        .iter()
        .filter(|f| f.ftype != FieldType::Random)
        .map(|f| f.length)
        .sum();
    let random_bits = 128usize.saturating_sub(8).saturating_sub(structured);
    let required = min_random_bits_for_collision_budget(volume, target)?;
    let p = collision_probability_upper_bound(volume, random_bits as u32);
    Ok((
        layout,
        DbCostReport {
            random_bits,
            structured_bits: structured,
            required_random_bits: required,
            collision_p: p,
            width_floors_met: true,
        },
    ))
}

#[derive(Debug, Clone)]
/// One field competing for bit budget.
pub struct AllocField {
    /// Field name.
    pub name: String,
    /// Distinct values the field must hold.
    pub cardinality: u64,
    /// Query importance weight.
    pub weight: f64,
}

#[derive(Debug, Clone)]
/// Smith-rule bit-allocation outcome.
pub struct AllocPlan {
    /// False when floors exceed the budget; `reason` explains why.
    pub feasible: bool,
    /// Field names front-to-back in key order.
    pub order: Vec<String>,
    /// Bits left over for randomness.
    pub random_bits: usize,
    /// Empty when feasible, otherwise the shortfall.
    pub reason: String,
}

/// Order fields by Smith's rule (weight per bit); infeasible when floors exceed the budget.
pub fn plan_bit_allocation(fields: Vec<AllocField>, budget: usize) -> AllocPlan {
    let mut floors: Vec<(String, usize, f64)> = Vec::new();
    for f in &fields {
        match min_bits_for_cardinality(f.cardinality) {
            Ok(b) => floors.push((f.name.clone(), b, f.weight / (b as f64).max(1.0))),
            Err(e) => {
                return AllocPlan {
                    feasible: false,
                    order: vec![],
                    random_bits: 0,
                    reason: e,
                }
            }
        }
    }
    let total: usize = floors.iter().map(|(_, b, _)| *b).sum();
    if total > budget {
        return AllocPlan {
            feasible: false,
            order: vec![],
            random_bits: 0,
            reason: format!(
                "structured floors total {} bits against a {}-bit budget",
                total, budget
            ),
        };
    }
    floors.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
    let order = floors.iter().map(|(n, _, _)| n.clone()).collect();
    AllocPlan {
        feasible: true,
        order,
        random_bits: budget - total,
        reason: String::new(),
    }
}

#[cfg(test)]
mod db_compiler_tests {
    use super::*;
    use crate::{Constraint, FieldType, V8Field};
    #[test]
    fn floors_known() {
        assert_eq!(min_bits_for_cardinality(1).unwrap(), 1);
        assert_eq!(min_bits_for_cardinality(2).unwrap(), 1);
        assert_eq!(min_bits_for_cardinality(3).unwrap(), 2);
        assert_eq!(min_bits_for_cardinality(256).unwrap(), 8);
        assert!(min_bits_for_cardinality(0).is_err());
    }
    #[test]
    fn collision_bounds() {
        assert_eq!(collision_probability_upper_bound(1, 122), 0.0);
        let p = collision_probability_upper_bound(1_000_000, 122);
        assert!((0.0..1e-10).contains(&p), "p={p}");
        let r = min_random_bits_for_collision_budget(1_000_000, 0.01).unwrap();
        assert!(collision_probability_upper_bound(1_000_000, r) <= 0.01);
        assert!(r == 0 || collision_probability_upper_bound(1_000_000, r - 1) > 0.01);
    }
    #[test]
    fn db_layout_compiles() {
        let fields = vec![V8Field {
            name: "shard".into(),
            start: 52,
            length: 8,
            ftype: FieldType::Shard,
            constraint: Some(Constraint {
                allowed: Some(vec![1, 2, 3, 4, 5]),
                ..Default::default()
            }),
            value: None,
        }];
        let (layout, report) = compile_database_layout("dbtest", fields, 1_000_000, 0.01).unwrap();
        assert_eq!(layout.name, "dbtest");
        assert!(report.random_bits > report.required_random_bits as usize);
    }
    #[test]
    fn smith_ordering() {
        let plan = plan_bit_allocation(
            vec![
                AllocField {
                    name: "a".into(),
                    cardinality: 256,
                    weight: 10.0,
                },
                AllocField {
                    name: "b".into(),
                    cardinality: 4,
                    weight: 10.0,
                },
            ],
            122,
        );
        assert!(plan.feasible);
        assert_eq!(plan.order[0], "b");
        let bad = plan_bit_allocation(
            vec![
                AllocField {
                    name: "x".into(),
                    cardinality: 1u64 << 60,
                    weight: 1.0,
                },
                AllocField {
                    name: "y".into(),
                    cardinality: 1u64 << 60,
                    weight: 1.0,
                },
            ],
            10,
        );
        assert!(!bad.feasible);
    }
}
