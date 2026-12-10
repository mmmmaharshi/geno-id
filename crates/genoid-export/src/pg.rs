//! PostgreSQL DDL generation for GenoID v8 layouts.
//!
//! The extension is SQL-only: a generic bit extractor, a v8 predicate, then
//! per-layout extractor functions, check constraints, partitions, and an
//! optional fixture. It needs no compiled shared library, so it loads on any
//! PostgreSQL 13+ server.

use genoid::{validate_layout, Constraint, FieldType, V8Field, V8Layout};

fn ident(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 1);
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || out.as_bytes()[0].is_ascii_digit() {
        out.insert(0, '_');
    }
    out
}

fn field_fn(layout: &V8Layout, field: &V8Field) -> String {
    format!("genoid.{}_{}", ident(&layout.name), ident(&field.name))
}

fn literal(v: u64) -> String {
    v.to_string()
}

/// Generic SQL objects shared by every layout.
pub fn pg_extension_sql() -> String {
    let mut s = String::new();
    s.push_str("CREATE SCHEMA IF NOT EXISTS genoid;\n");
    s.push_str(
        "CREATE OR REPLACE FUNCTION genoid.bits(u uuid, start_bit integer, len integer)\n         RETURNS numeric LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE AS $$\n         SELECT coalesce(sum(\n           (((get_byte(uuid_send(u), (start_bit + i) / 8)::integer >> (7 - ((start_bit + i) % 8))) & 1)::numeric)\n           * (2::numeric ^ (len - 1 - i))\n         ), 0)\n         FROM generate_series(0, len - 1) AS i\n$$;\n",
    );
    s.push_str(
        "CREATE OR REPLACE FUNCTION genoid.is_v8(u uuid)\n         RETURNS boolean LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE AS $$\n         SELECT ((get_byte(uuid_send(u), 6) >> 4) = 8)\n            AND ((get_byte(uuid_send(u), 8) >> 6) = 2)\n$$;\n",
    );
    s.push_str(
        "DO $$ BEGIN\n           CREATE DOMAIN genoid.v8 AS uuid CHECK (genoid.is_v8(VALUE));\n         EXCEPTION WHEN duplicate_object THEN NULL; END $$;\n",
    );
    s
}

fn field_ddl(layout: &V8Layout, field: &V8Field) -> String {
    let fn_name = field_fn(layout, field);
    let mut s = format!(
        "CREATE OR REPLACE FUNCTION {fn_name}(u uuid)\n         RETURNS numeric LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE AS $$\n         SELECT genoid.bits(u, {}, {});\n$$;\n",
        field.start, field.length
    );
    if let Some(c) = &field.constraint {
        let check = constraint_check(&fn_name, c);
        if !check.is_empty() {
            s.push_str(&check);
        }
    }
    if field.ftype == FieldType::Fixed {
        s.push_str(&format!(
            "-- fixed {} = {}\n",
            field.name,
            field.value.unwrap_or(0)
        ));
    }
    s
}

fn constraint_check(fn_name: &str, c: &Constraint) -> String {
    let mut parts = Vec::new();
    if let Some(a) = &c.allowed {
        if !a.is_empty() {
            let vals = a.iter().map(|v| literal(*v)).collect::<Vec<_>>().join(", ");
            parts.push(format!("{fn_name}(id) IN ({vals})"));
        }
    }
    if let Some(mn) = c.min {
        if c.allowed.is_none() {
            parts.push(format!("{fn_name}(id) >= {mn}"));
        }
    }
    if let Some(mx) = c.max {
        if c.allowed.is_none() {
            parts.push(format!("{fn_name}(id) <= {mx}"));
        }
    }
    if parts.is_empty() {
        return String::new();
    }
    format!("-- check {fn_name}: {}\n", parts.join(" AND "))
}

fn check_clause(layout: &V8Layout, field: &V8Field) -> Option<String> {
    let c = field.constraint.as_ref()?;
    if c.monotonic {
        return None;
    }
    let fn_name = field_fn(layout, field);
    let mut parts = Vec::new();
    if let Some(a) = &c.allowed {
        if !a.is_empty() {
            let vals = a.iter().map(|v| literal(*v)).collect::<Vec<_>>().join(", ");
            parts.push(format!("{fn_name}(id) IN ({vals})"));
        }
    }
    if c.allowed.is_none() {
        if let Some(mn) = c.min {
            parts.push(format!("{fn_name}(id) >= {mn}"));
        }
        if let Some(mx) = c.max {
            parts.push(format!("{fn_name}(id) <= {mx}"));
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" AND "))
    }
}

/// Generate a complete PostgreSQL script for one layout.
///
/// When partition_by names a shard field with an allowed list, the table is
/// PARTITION BY LIST over that field's extractor and one child table is
/// created per allowed value.
pub fn pg_ddl(
    layout: &V8Layout,
    table: &str,
    partition_by: Option<&str>,
) -> Result<String, String> {
    validate_layout(layout)?;
    let table = ident(table);
    let mut s = pg_extension_sql();
    s.push('\n');
    for f in &layout.fields {
        if f.name.starts_with("rand_") {
            continue;
        }
        s.push_str(&field_ddl(layout, f));
    }
    let mut checks: Vec<String> = Vec::new();
    for f in &layout.fields {
        if f.name.starts_with("rand_") {
            continue;
        }
        if let Some(c) = check_clause(layout, f) {
            checks.push(c);
        }
        if f.ftype == FieldType::Fixed {
            checks.push(format!(
                "{}(id) = {}",
                field_fn(layout, f),
                f.value.unwrap_or(0)
            ));
        }
    }
    let check_sql = checks
        .iter()
        .map(|c| format!("    CHECK ({c})"))
        .collect::<Vec<_>>()
        .join(",\n");
    let partition_name = partition_by.map(|s| s.to_string());
    match partition_by {
        None => {
            s.push_str(&format!(
                "CREATE TABLE {table} (\n    id genoid.v8 PRIMARY KEY,\n    payload bytea,\n{check_sql}\n);\n"
            ));
        }
        Some(name) => {
            let field = layout
                .fields
                .iter()
                .find(|f| f.name == name)
                .ok_or_else(|| format!("partition field {name} not found"))?;
            let allowed = field
                .constraint
                .as_ref()
                .and_then(|c| c.allowed.clone())
                .filter(|a| !a.is_empty())
                .ok_or_else(|| format!("partition field {name} needs an allowed list"))?;
            let fn_name = field_fn(layout, field);
            s.push_str(&format!(
                "CREATE TABLE {table} (\n    id genoid.v8 NOT NULL,\n    payload bytea,\n{check_sql}\n) PARTITION BY LIST ({fn_name}(id));\n"
            ));
            for v in allowed {
                s.push_str(&format!(
                    "CREATE TABLE {}_p{} PARTITION OF {} FOR VALUES IN ({});\n",
                    table,
                    v,
                    table,
                    literal(v)
                ));
            }
            s.push_str(&format!(
                "CREATE INDEX {}_partition_idx ON {} (({}(id)));\n",
                table, table, fn_name
            ));
        }
    }
    // Planner objects: one expression index per declared field (the
    // partition field already has its index) and expression statistics for
    // every bounded field, so selectivity estimation sees the same
    // expressions the queries use.
    for f in &layout.fields {
        if f.name.starts_with("rand_") || partition_name.as_deref() == Some(f.name.as_str()) {
            continue;
        }
        s.push_str(&format!(
            "CREATE INDEX {}_{}_idx ON {} (({}(id)));\n",
            table,
            ident(&f.name),
            table,
            field_fn(layout, f)
        ));
    }
    for f in &layout.fields {
        if f.name.starts_with("rand_") {
            continue;
        }
        if let Some(c) = &f.constraint {
            if c.allowed.is_some() || c.min.is_some() || c.max.is_some() {
                s.push_str(&format!(
                    "CREATE STATISTICS {}_{}_stats ON ({}(id)) FROM {};\n",
                    table,
                    ident(&f.name),
                    field_fn(layout, f),
                    table
                ));
            }
        }
    }
    s.push_str(&format!("-- ANALYZE {table}; -- run after loading data\n"));
    Ok(s)
}

/// SQL that replaces the pure-SQL bit extractor with the native accelerator.
///
/// The library name is bare, so it is resolved through dynamic_library_path.
pub fn pg_native_sql() -> String {
    "CREATE OR REPLACE FUNCTION genoid.bits(u uuid, start_bit integer, len integer)\n\
     RETURNS numeric LANGUAGE C IMMUTABLE STRICT PARALLEL SAFE\n\
     AS 'genoid_native', 'genoid_c_bits';\n\
     CREATE OR REPLACE FUNCTION genoid.is_v8(u uuid)\n\
     RETURNS boolean LANGUAGE C IMMUTABLE STRICT PARALLEL SAFE\n\
     AS 'genoid_native', 'genoid_c_is_v8';\n"
        .to_string()
}

/// Emit seeded inserts for a live-Postgres fixture.
pub fn pg_fixture(layout: &V8Layout, table: &str, n: usize) -> Result<String, String> {
    validate_layout(layout)?;
    let table = ident(table);
    let mut rng = genoid::SeededRng::new(0xDEADBEEF, 0x4F15F00D);
    let ids = genoid::gen_structured_many_seeded_at(layout, n, 1_700_000_000_000, &mut rng);
    let mut s = String::new();
    s.push_str(&format!("INSERT INTO {table} (id, payload) VALUES\n"));
    for (i, id) in ids.iter().enumerate() {
        let sep = if i + 1 == ids.len() { ";" } else { "," };
        s.push_str(&format!("  ('{id}', NULL){sep}\n"));
    }
    Ok(s)
}

/// Schema and CSV fixtures for the PostgreSQL position sweep.
pub struct PositionSweep {
    /// Extension plus three tables and the prefix helper.
    pub schema: String,
    /// (table suffix, CSV body) for shard_first, shard_52, shard_56.
    pub fixtures: Vec<(String, String)>,
}

fn sweep_shard(start: usize) -> V8Field {
    V8Field {
        name: "shard".into(),
        start,
        length: 8,
        ftype: FieldType::Shard,
        constraint: Some(Constraint {
            allowed: Some(vec![0, 1, 2, 3, 4]),
            ..Default::default()
        }),
        value: None,
    }
}

fn sweep_timestamp(start: usize) -> V8Field {
    V8Field {
        name: "timestamp".into(),
        start,
        length: 48,
        ftype: FieldType::TimestampMs,
        constraint: None,
        value: None,
    }
}

/// Build the three layouts and seeded CSVs used by scripts/pg-position-sweep.ps1.
///
/// These sweep layouts are not the locality benchmark's shard_first layout: they
/// carry a 48-bit timestamp and shard values 0..=4, while the benchmark uses a
/// 40-bit timestamp and shard values 1..=5. Table names are pinned by the sweep
/// script and the archived results.
pub fn pg_position_sweep(rows: usize) -> Result<PositionSweep, String> {
    let rows = rows.max(1);
    let layouts = vec![
        (
            "shard_first",
            genoid::complete_layout("shard_first", vec![sweep_shard(0), sweep_timestamp(66)]),
        ),
        (
            "shard_52",
            genoid::complete_layout("shard_52", vec![sweep_timestamp(0), sweep_shard(52)]),
        ),
        (
            "shard_56",
            genoid::complete_layout("shard_56", vec![sweep_timestamp(0), sweep_shard(56)]),
        ),
    ];
    let mut schema = pg_extension_sql();
    schema.push_str(
        "CREATE OR REPLACE FUNCTION genoid.prefix_uuid(v integer) RETURNS uuid\n         LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE AS $$\n         SELECT (substr(h,1,8)||'-'||substr(h,9,4)||'-'||substr(h,13,4)||'-'||substr(h,17,4)||'-'||substr(h,21,12))::uuid\n         FROM (SELECT lpad(to_hex(v),2,'0')||repeat('00',15) AS h) x\n$$;\n",
    );
    for (name, _) in &layouts {
        schema.push_str(&format!(
            "CREATE TABLE sweep_{name} (id genoid.v8 PRIMARY KEY);\n"
        ));
    }
    let mut fixtures = Vec::new();
    for (name, layout) in layouts {
        validate_layout(&layout)?;
        let mut rng = genoid::SeededRng::new(0xDEADBEEF, 0x4F15F00D);
        let ids = genoid::gen_structured_many_seeded_at(&layout, rows, 1_700_000_000_000, &mut rng);
        let csv = ids.join("\n") + "\n";
        fixtures.push((name.to_string(), csv));
    }
    Ok(PositionSweep { schema, fixtures })
}
