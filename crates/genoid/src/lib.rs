//! GenoID — core UUID generation + structured v8 composition.
#![deny(missing_docs)]

pub mod baselines;
mod bits;
mod bounded;
mod compiler;
mod dist;
mod generators;
#[cfg(kani)]
mod kani_proofs;
mod layout_hash;
mod net;
mod pool;
mod registry;
mod relational;
mod relational_graph;
mod rng;
mod secure;
mod store;
mod structured;
mod uuid;
pub use bounded::{bounded_u128, bounded_u64};
pub use compiler::{
    domain_size, expected_cost, generate_rust, plan_from_trace, plan_from_trace_cost, plan_layout,
    plan_layout_with_cost, required_residual, BitAllocationReport, CostModel, FieldSpec, FillOp,
    FillPlan, FillStep, Interpreter, PlannedLayout, Query, QueryKind, Role, Trace, TraceQuery,
    Workload, FILL_PLAN_VERSION,
};
pub use dist::{
    AllocError, CounterAllocator, DistributedGenerator, DurableStore, FileStore,
    HybridLogicalClock, HybridTimestamp, InMemoryCounterAllocator, Lease, MemoryStore,
};
pub use generators::{gen_hash_uuid, gen_math_random, gen_v4_native, gen_v7, gen_v7_at};
pub use net::{serve_counter_allocator, HttpCounterAllocator};
pub use pool::{
    gen_genoid, mutate_child, scramble_byte, BufferedV8, GenoPool, GENO_ENTRY_BYTES,
    GENO_POOL_DEFAULT,
};
pub use registry::{
    layout_id, layout_id_hex, layout_signature, plan_migration, verify_layout_signature, FieldMap,
    LayoutRegistry, MigrationPlan, MigrationStatus, PersistentLayoutRegistry,
};
pub use relational::{
    gen_relational_sealed, gen_relational_sealed_at, gen_relational_single,
    gen_relational_single_at, try_gen_relational_sealed_at, try_gen_relational_single_at,
    verify_relational, verify_relational_sealed, RelationalIdGenerator, RelationalLayout,
    V8Relation,
};
pub use rng::{Entropy, OsRng, SeededRng};
pub use secure::{hmac_sha256, mask, seal, unmask, verify};
pub use structured::{
    allowed_ok, complete_layout, compose_structured, compose_structured_compiled,
    conformance_layout, copy_field, dbkey_fields, dbkey_layout, dbkey_layout_from,
    eventsourcing_layout, force_version_variant, gen_structured_joint_at, gen_structured_many,
    gen_structured_many_at, gen_structured_many_seeded_at, gen_structured_single,
    gen_structured_single_at, get_field_value, get_structured_generation_mode, multitenant_layout,
    read_field_u64, read_structured_map, repair_constraints, repair_constraints_entropy,
    stamp_version_variant, try_gen_structured_single_at, validate_id, validate_layout,
    write_field_value, CompiledLayout, Constraint, DbkeySpec, FieldType, JointGenerator,
    StructuredGenerator, V8Field, V8Layout,
};
pub use uuid::{hex_val, to_uuid_string, try_to_uuid_string, uuid_to_bytes, STANDARD_FREE_MASK};

/// Recommended API surface with general, descriptive names.
///
/// The facade is layered for progressive disclosure:
///
/// - [`prelude`](self) is the common path: layouts and stateful structured IDs.
/// - [`prelude::relational`](self::relational) adds cross-field relations.
/// - [`prelude::security`](self::security) adds integrity tags and concealment.
/// - [`prelude::distributed`](self::distributed) adds leased counters.
/// - [`prelude::planner`](self::planner) adds workload-driven allocation.
///
/// These are additive aliases: every root export remains available for
/// compatibility. One path is recommended per purpose.
///
/// ```
/// use genoid::prelude::*;
///
/// let layout = complete_layout(
///     "demo",
///     vec![Field {
///         name: "shard".into(),
///         start: 0,
///         length: 8,
///         ftype: FieldType::Shard,
///         constraint: Some(Constraint {
///             allowed: Some(vec![1, 2, 3]),
///             ..Default::default()
///         }),
///         value: None,
///     }],
/// );
/// validate_layout(&layout).unwrap();
/// let mut gen = StructuredIdGenerator::new(layout.clone(), OsRng).unwrap();
/// let id = gen.next_id();
/// assert_eq!(id.len(), 36);
/// let fields = read_structured_fields(&id, &layout).unwrap();
/// assert!(fields.contains_key("shard"));
/// ```
pub mod prelude {
    pub use crate::{
        complete_layout, dbkey_layout as sample_layout, gen_genoid as generate_uuid,
        read_structured_map as read_structured_fields, validate_layout, Constraint, FieldType,
        JointGenerator as StructuredIdGenerator, OsRng, V8Field as Field, V8Layout as Layout,
    };

    /// Relational add-on: stateful relational streams and verification.
    pub mod relational {
        pub use crate::{
            verify_relational as verify_relational_id,
            verify_relational_sealed as verify_relational_id_sealed, RelationalIdGenerator,
            RelationalLayout, V8Relation as Relation,
        };
    }

    /// Integrity and concealment add-on.
    pub mod security {
        pub use crate::{mask, seal, unmask, verify};
    }

    /// Leased-counter distribution add-on.
    pub mod distributed {
        pub use crate::{
            DistributedGenerator, FileStore, HybridTimestamp,
            InMemoryCounterAllocator as LocalCounterAllocator, Lease,
        };
    }

    /// Workload-driven layout planner add-on.
    pub mod planner {
        pub use crate::{plan_from_trace, FieldSpec, PlannedLayout, Query, QueryKind, Role};
    }
}

pub use prelude::distributed::LocalCounterAllocator;
pub use prelude::relational::{verify_relational_id, verify_relational_id_sealed, Relation};
/// General names re-exported at the crate root.
///
/// The same items are available from [`prelude`]; the root re-export keeps
/// `use genoid::*` sufficient for the common path with no module prefix.
pub use prelude::{
    generate_uuid, read_structured_fields, sample_layout, Field, Layout, StructuredIdGenerator,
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
            start: 8,
            length: 8,
            ftype: FieldType::Random,
            constraint: None,
            value: None,
        };
        dst[0] = 0xEE;
        dst[1] = 0x00;
        dst[2] = 0xEE;
        copy_field(&mut dst, &src, &f);
        assert_eq!(dst[1], src[1]);
        assert_eq!(dst[0], 0xEE);
        assert_eq!(dst[2], 0xEE);
        assert_eq!(get_field_value(&dst, &f), get_field_value(&src, &f));
    }
}
