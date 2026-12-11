//! Exact sampling for overlapping cross-field relations.
//!
//! Disjoint relations reduce to independent uniform draws. When a field
//! belongs to more than one relation the joint distribution is a factor
//! graph, and this module samples it exactly by recursive conditioning with
//! a min-fill order and frontier memoization.

use std::collections::{HashMap, HashSet};

use crate::bounded_u128;
use crate::rng::Entropy;
use crate::structured::{write_field_value, V8Field, V8Layout};

use super::V8Relation;

const MAX_EXACT_STATES: u128 = 100_000_000;

struct Factor {
    vars: Vec<usize>,
    allowed: Vec<Vec<u64>>,
}

pub(crate) struct RelationGraph {
    names: Vec<String>,
    fields: Vec<usize>,
    domains: Vec<Vec<u64>>,
    factors: Vec<Factor>,
    order: Vec<usize>,
    width: usize,
    frontier: Vec<Vec<usize>>,
}

fn value_ok(field: &V8Field, value: u64) -> bool {
    match &field.constraint {
        None => true,
        Some(c) => {
            if c.allowed.as_ref().is_some_and(|a| !a.contains(&value)) {
                return false;
            }
            if c.min.is_some_and(|m| value < m) {
                return false;
            }
            if c.max.is_some_and(|m| value > m) {
                return false;
            }
            true
        }
    }
}

fn index_names(base: &V8Layout, relations: &[V8Relation]) -> (Vec<String>, HashMap<String, usize>) {
    let mut names = Vec::new();
    let mut index = HashMap::new();
    for r in relations {
        for name in &r.fields {
            if !index.contains_key(name) {
                index.insert(name.clone(), names.len());
                names.push(name.clone());
            }
        }
    }
    for name in &names {
        assert!(
            base.fields.iter().any(|f| &f.name == name),
            "relation field validated"
        );
    }
    (names, index)
}

fn build_domains(
    base: &V8Layout,
    relations: &[V8Relation],
    names: &[String],
    index: &HashMap<String, usize>,
) -> Result<(Vec<usize>, Vec<Vec<u64>>), String> {
    let fields: Vec<usize> = names
        .iter()
        .map(|n| {
            base.fields
                .iter()
                .position(|f| &f.name == n)
                .expect("field")
        })
        .collect();
    let mut sets = vec![HashSet::new(); names.len()];
    for r in relations {
        for tuple in &r.allowed {
            for (name, value) in r.fields.iter().zip(tuple) {
                let i = index[name];
                if value_ok(&base.fields[fields[i]], *value) {
                    sets[i].insert(*value);
                }
            }
        }
    }
    let mut domains = Vec::with_capacity(names.len());
    for (i, set) in sets.iter().enumerate() {
        if set.is_empty() {
            return Err(format!("field {} has no admissible value", names[i]));
        }
        let mut values: Vec<u64> = set.iter().copied().collect();
        values.sort_unstable();
        domains.push(values);
    }
    Ok((fields, domains))
}

fn build_factors(
    base: &V8Layout,
    relations: &[V8Relation],
    index: &HashMap<String, usize>,
) -> Result<Vec<Factor>, String> {
    let mut factors = Vec::with_capacity(relations.len());
    for r in relations {
        let vars: Vec<usize> = r.fields.iter().map(|name| index[name]).collect();
        let field_refs: Vec<&V8Field> = r
            .fields
            .iter()
            .map(|name| base.fields.iter().find(|f| &f.name == name).expect("field"))
            .collect();
        let mut allowed = Vec::new();
        for tuple in &r.allowed {
            if tuple
                .iter()
                .zip(&field_refs)
                .all(|(value, field)| value_ok(field, *value))
            {
                allowed.push(tuple.clone());
            }
        }
        allowed.sort_unstable();
        allowed.dedup();
        if allowed.is_empty() {
            return Err(format!("relation {} has no admissible tuple", r.name));
        }
        factors.push(Factor { vars, allowed });
    }
    Ok(factors)
}

fn min_fill_order(n: usize, factors: &[Factor]) -> (Vec<usize>, usize) {
    let mut adj = vec![vec![false; n]; n];
    for f in factors {
        for i in 0..f.vars.len() {
            for j in i + 1..f.vars.len() {
                let (a, b) = (f.vars[i], f.vars[j]);
                adj[a][b] = true;
                adj[b][a] = true;
            }
        }
    }
    let mut remaining: Vec<usize> = (0..n).collect();
    let mut order = Vec::with_capacity(n);
    let mut width = 0usize;
    while !remaining.is_empty() {
        let mut best = remaining[0];
        let mut best_key = (usize::MAX, usize::MAX);
        for &v in &remaining {
            let neigh: Vec<usize> = remaining
                .iter()
                .copied()
                .filter(|u| *u != v && adj[v][*u])
                .collect();
            let mut fill = 0usize;
            for i in 0..neigh.len() {
                for j in i + 1..neigh.len() {
                    if !adj[neigh[i]][neigh[j]] {
                        fill += 1;
                    }
                }
            }
            let key = (fill, neigh.len());
            if key < best_key {
                best_key = key;
                best = v;
            }
        }
        let neigh: Vec<usize> = remaining
            .iter()
            .copied()
            .filter(|u| *u != best && adj[best][*u])
            .collect();
        width = width.max(neigh.len());
        for i in 0..neigh.len() {
            for j in i + 1..neigh.len() {
                adj[neigh[i]][neigh[j]] = true;
                adj[neigh[j]][neigh[i]] = true;
            }
        }
        remaining.retain(|u| *u != best);
        order.push(best);
    }
    (order, width)
}

fn separators(n: usize, factors: &[Factor], order: &[usize]) -> Vec<Vec<usize>> {
    let mut pos = vec![0usize; n];
    for (i, v) in order.iter().enumerate() {
        pos[*v] = i;
    }
    let mut frontier = vec![Vec::new(); n];
    for i in 0..n {
        let later: HashSet<usize> = order[i..].iter().copied().collect();
        let mut set = HashSet::new();
        for f in factors {
            if f.vars.iter().any(|v| later.contains(v)) {
                for v in &f.vars {
                    if pos[*v] < i {
                        set.insert(*v);
                    }
                }
            }
        }
        let mut values: Vec<usize> = set.into_iter().collect();
        values.sort_unstable();
        frontier[i] = values;
    }
    frontier
}

fn exact_cost(domains: &[Vec<u64>], frontier: &[Vec<usize>]) -> Option<u128> {
    let max_domain = domains.iter().map(Vec::len).max().unwrap_or(0) as u128;
    let width = frontier.iter().map(Vec::len).max().unwrap_or(0) as u32;
    max_domain
        .checked_pow(width + 1)
        .and_then(|pow| pow.checked_mul(frontier.len() as u128))
}

impl RelationGraph {
    pub(crate) fn build(base: &V8Layout, relations: &[V8Relation]) -> Result<Self, String> {
        let (names, index) = index_names(base, relations);
        let (fields, domains) = build_domains(base, relations, &names, &index)?;
        let factors = build_factors(base, relations, &index)?;
        let (order, width) = min_fill_order(names.len(), &factors);
        let frontier = separators(names.len(), &factors, &order);
        if exact_cost(&domains, &frontier).is_none_or(|c| c > MAX_EXACT_STATES) {
            return Err("overlapping relations exceed the exact-sampling budget".into());
        }
        let graph = Self {
            names,
            fields,
            domains,
            factors,
            order,
            width,
            frontier,
        };
        let mut assignment = vec![None; graph.names.len()];
        let mut memo = HashMap::new();
        if graph.count(0, &mut assignment, &mut memo) == 0 {
            return Err("relations have no joint assignment".into());
        }
        Ok(graph)
    }

    fn consistent(&self, assignment: &[Option<u64>]) -> bool {
        self.factors.iter().all(|f| {
            if !f.vars.iter().all(|v| assignment[*v].is_some()) {
                return true;
            }
            let tuple: Vec<u64> = f
                .vars
                .iter()
                .map(|v| assignment[*v].expect("assigned"))
                .collect();
            f.allowed.binary_search(&tuple).is_ok()
        })
    }

    fn frontier_key(&self, i: usize, assignment: &[Option<u64>]) -> Vec<u64> {
        self.frontier[i]
            .iter()
            .map(|v| assignment[*v].expect("separator assigned"))
            .collect()
    }

    fn count(
        &self,
        i: usize,
        assignment: &mut [Option<u64>],
        memo: &mut HashMap<(usize, Vec<u64>), u128>,
    ) -> u128 {
        if i == self.order.len() {
            return 1;
        }
        let key = self.frontier_key(i, assignment);
        if let Some(total) = memo.get(&(i, key.clone())) {
            return *total;
        }
        let var = self.order[i];
        let mut total = 0u128;
        for &value in &self.domains[var] {
            assignment[var] = Some(value);
            if self.consistent(assignment) {
                total = total.saturating_add(self.count(i + 1, assignment, memo));
            }
        }
        assignment[var] = None;
        if total > 0 {
            memo.insert((i, key), total);
        }
        total
    }

    pub(crate) fn total(&self) -> u128 {
        let mut assignment = vec![None; self.names.len()];
        let mut memo = HashMap::new();
        self.count(0, &mut assignment, &mut memo)
    }

    pub(crate) fn width(&self) -> usize {
        self.width
    }

    pub(crate) fn sample(&self, entropy: &mut impl Entropy) -> Vec<u64> {
        let mut assignment = vec![None; self.names.len()];
        let mut memo = HashMap::new();
        for i in 0..self.order.len() {
            let var = self.order[i];
            let mut counts = Vec::with_capacity(self.domains[var].len());
            let mut total = 0u128;
            for &value in &self.domains[var] {
                assignment[var] = Some(value);
                let c = if self.consistent(&assignment) {
                    self.count(i + 1, &mut assignment, &mut memo)
                } else {
                    0
                };
                counts.push(c);
                total = total.saturating_add(c);
            }
            let draw = bounded_u128(entropy, total);
            let mut acc = 0u128;
            let mut chosen = self.domains[var][0];
            for (j, &value) in self.domains[var].iter().enumerate() {
                acc = acc.saturating_add(counts[j]);
                if draw < acc {
                    chosen = value;
                    break;
                }
            }
            assignment[var] = Some(chosen);
        }
        assignment
            .into_iter()
            .map(|value| value.expect("sampled value"))
            .collect()
    }

    pub(crate) fn sample_into(
        &self,
        base: &V8Layout,
        bytes: &mut [u8; 16],
        entropy: &mut impl Entropy,
    ) {
        let values = self.sample(entropy);
        for (i, value) in values.iter().enumerate() {
            write_field_value(bytes, &base.fields[self.fields[i]], *value);
        }
    }
}
