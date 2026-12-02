//! GenoID Rust port — core UUID generation + structured v8 composition.
//! Faithful port of src/algo.ts (base generators + structured framework).
#![deny(missing_docs)]

pub mod baselines;
mod compiled;
mod db;
mod generators;
mod pool;
mod rng;
mod structured;
mod util;
mod uuid;
mod workload;

pub use compiled::{
    compile_layout, gen_structured_direct, layout_structure_key, layout_uniformity_report,
    CompiledLayout, UniformityRow,
};
pub use db::{
    collision_probability_upper_bound, compile_database_layout, min_bits_for_cardinality,
    min_random_bits_for_collision_budget, plan_bit_allocation, AllocField, AllocPlan, DbCostReport,
};
pub use generators::{gen_hash_uuid, gen_math_random, gen_v4_native, gen_v7, gen_v7_at};
pub use pool::{
    gen_genoid, mutate_child, scramble_byte, validate_pool_sizes, GenoPool, PoolSizes,
    GENO_ENTRY_BYTES, GENO_POOL_DEFAULT,
};
pub use rng::SeededRng;
pub use structured::{
    allowed_ok, complete_layout, compose_structured, conformance_layout, copy_field, dbkey_layout,
    eventsourcing_layout, force_version_variant, gen_structured_many, gen_structured_many_at,
    gen_structured_single, gen_structured_single_at, get_field_value,
    get_structured_generation_mode, multitenant_layout, read_field_u64, read_structured_map,
    repair_constraints, validate_layout, write_field_value, Constraint, FieldType, V8Field,
    V8Layout,
};
pub use util::{
    derive_worker_id, experimental_integrity_tag, experimental_integrity_verify, split_ms_frac,
    stego_open, stego_seal,
};
pub use uuid::{hex_val, to_uuid_string, uuid_to_bytes};
pub use workload::{
    infer_workload, FieldProfile, InferredWorkload, TraceEvent, WorkloadProfile, WorkloadRole,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::fill_random;

    #[test]
    fn uuid_format() {
        let b = uuid_to_bytes("123e4567-e89b-12d3-a456-426614174000").unwrap();
        assert_eq!(to_uuid_string(&b), "123e4567-e89b-12d3-a456-426614174000");
    }

    #[test]
    fn scramble_known() {
        // rotl3(0xAB)=0x5D, 0xAB^0x5D=0xF6
        assert_eq!(scramble_byte(0xAB), 0xF6);
        assert_eq!(scramble_byte(0x00), 0x00);
    }

    #[test]
    fn version_variant_nibbles() {
        let mut pool = GenoPool::new(8);
        for _ in 0..32 {
            let s = pool.next_id();
            let b = uuid_to_bytes(&s).unwrap();
            assert_eq!(b[6] >> 4, 0x8, "version nibble must be 8, got {}", s);
            assert!((b[8] >> 6) == 0b10, "variant must be 10xx, got {}", s);
        }
    }

    #[test]
    fn v7_nibbles() {
        for _ in 0..16 {
            let b = uuid_to_bytes(&gen_v7()).unwrap();
            assert_eq!(b[6] >> 4, 0x7);
            assert_eq!(b[8] >> 6, 0b10);
        }
    }

    #[test]
    fn field_roundtrip_wide() {
        // 40-bit field (tests >32-bit path that once truncated)
        let layout = conformance_layout();
        let wide = layout.fields.iter().find(|f| f.name == "wide").unwrap();
        assert!(wide.length == 40);
        let mut bytes = [0u8; 16];
        fill_random(&mut bytes);
        write_field_value(&mut bytes, wide, 0xABCDE12345u64 & ((1u64 << 40) - 1));
        let v = get_field_value(&bytes, wide);
        assert_eq!(v, 0xABCDE12345u128 & ((1u128 << 40) - 1));
    }

    #[test]
    fn structured_constraints_hold() {
        for layout in [
            dbkey_layout(),
            multitenant_layout(),
            eventsourcing_layout(),
            conformance_layout(),
        ] {
            validate_layout(&layout).unwrap();
            for s in gen_structured_many(&layout, 50) {
                let b = uuid_to_bytes(&s).unwrap();
                assert_eq!(b[6] >> 4, 0x8);
                assert_eq!(b[8] >> 6, 0b10);
                for f in &layout.fields {
                    if let Some(c) = &f.constraint {
                        let v = read_field_u64(&b, f);
                        if c.monotonic {
                            continue;
                        }
                        assert!(
                            allowed_ok(c, v),
                            "layout {} field {} value {} violates {:?}",
                            layout.name,
                            f.name,
                            v,
                            c.allowed
                        );
                    }
                    if f.ftype == FieldType::Fixed {
                        assert_eq!(read_field_u64(&b, f), f.value.unwrap());
                    }
                }
            }
        }
    }

    #[test]
    fn seeded_rng_deterministic() {
        let mut r1 = SeededRng::new(1, 2);
        let mut r2 = SeededRng::new(1, 2);
        let mut a = [0u8; 64];
        let mut b = [0u8; 64];
        r1.fill(&mut a);
        r2.fill(&mut b);
        assert_eq!(a, b);
    }

    #[test]
    fn seeded_pool_deterministic() {
        let mut r1 = SeededRng::new(7, 9);
        let mut r2 = SeededRng::new(7, 9);
        let mut p1 = GenoPool::new(4);
        let mut p2 = GenoPool::new(4);
        p1.refill_seeded(&mut r1);
        p2.refill_seeded(&mut r2);
        for _ in 0..4 {
            assert_eq!(p1.next_id(), p2.next_id());
        }
    }
    #[test]
    fn copy_field_preserves() {
        let mut src = [0u8; 16];
        fill_random(&mut src);
        let mut dst = [0u8; 16];
        let f = V8Field {
            name: "t".into(),
            start: 3,
            length: 20,
            ftype: FieldType::Random,
            constraint: None,
            value: None,
        };
        copy_field(&mut dst, &src, &f);
        assert_eq!(get_field_value(&dst, &f), get_field_value(&src, &f));
    }
}
