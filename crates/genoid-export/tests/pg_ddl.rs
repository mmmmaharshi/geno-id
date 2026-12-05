//! PostgreSQL DDL generator tests (no server needed).

use genoid::{dbkey_layout, validate_id};
use genoid_export::pg::{pg_ddl, pg_extension_sql, pg_fixture};

#[test]
fn extension_sql_has_core_objects() {
    let s = pg_extension_sql();
    assert!(s.contains("CREATE SCHEMA IF NOT EXISTS genoid"));
    assert!(s.contains("genoid.bits"));
    assert!(s.contains("genoid.is_v8"));
    assert!(s.contains("uuid_send"));
}

#[test]
fn dbkey_ddl_has_extractors_checks_and_partitions() {
    let s = pg_ddl(&dbkey_layout(), "events", Some("shard")).unwrap();
    for needle in [
        "genoid.dbkey_timestamp",
        "genoid.dbkey_shard",
        "genoid.dbkey_counter",
        "PARTITION BY LIST (genoid.dbkey_shard(id))",
        "events_p1",
        "events_p5",
        "CREATE DOMAIN genoid.v8 AS uuid CHECK (genoid.is_v8(VALUE))",
        "id genoid.v8",
        "CHECK (genoid.dbkey_shard(id) IN (1, 2, 3, 4, 5))",
        "CREATE INDEX events_partition_idx ON events ((genoid.dbkey_shard(id)))",
    ] {
        assert!(s.contains(needle), "missing {needle}\n{s}");
    }
    assert!(!s.contains("rand_"), "filler fields must not leak into DDL");
}

#[test]
fn non_partitioned_table_has_a_primary_key() {
    let s = pg_ddl(&dbkey_layout(), "events", None).unwrap();
    assert!(s.contains("id genoid.v8 PRIMARY KEY"));
    assert!(!s.contains("PARTITION BY"));
}

#[test]
fn bad_partition_field_is_an_error() {
    let err = pg_ddl(&dbkey_layout(), "events", Some("missing")).unwrap_err();
    assert!(err.contains("not found"), "{err}");
}

#[test]
fn fixture_ids_are_valid_and_counted() {
    let layout = dbkey_layout();
    let s = pg_fixture(&layout, "events", 25).unwrap();
    assert_eq!(s.matches("('").count(), 25);
    for line in s.lines().skip(1) {
        let id = line
            .trim()
            .trim_start_matches("('")
            .split('\'')
            .next()
            .unwrap();
        assert!(validate_id(id, &layout), "{id}");
    }
}
