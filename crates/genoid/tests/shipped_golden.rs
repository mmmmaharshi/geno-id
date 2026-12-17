//! Golden streams from the shipped two-parent generator.
//!
//! The historical single-parent models are pinned by `src/golden-check`.
//! These vectors exercise the actual shipped path: `StructuredGenerator`
//! with a seeded entropy source, two parents, an 8-byte selector, repair of
//! both parents and the child, exact bounded draws, and the tick-keyed
//! counter. The independent Python implementation regenerates them from the
//! specification.

use genoid::{
    dbkey_layout, eventsourcing_layout, multitenant_layout, JointGenerator, SeededRng,
    StructuredGenerator, V8Layout,
};

const SEED0: u32 = 0xDEADBEEF;
const SEED1: u32 = 0x4F15F00D;
const N: usize = 1000;
const NOW_MS: u64 = 1_700_000_000_000;

fn generate(layout: V8Layout) -> Vec<String> {
    let mut gen = StructuredGenerator::new(layout, SeededRng::new(SEED0, SEED1)).expect("layout");
    (0..N).map(|_| gen.next_at(NOW_MS)).collect()
}

fn generate_joint(layout: V8Layout) -> Vec<String> {
    let mut gen = JointGenerator::new(layout, SeededRng::new(SEED0, SEED1)).expect("layout");
    (0..N).map(|_| gen.next_at(NOW_MS)).collect()
}

#[test]
fn shipped_golden_streams_match() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../golden");
    let cases = [
        ("shipped-dbkey.txt", dbkey_layout(), false),
        ("shipped-multitenant.txt", multitenant_layout(), false),
        ("shipped-eventsourcing.txt", eventsourcing_layout(), false),
        ("shipped-joint-dbkey.txt", dbkey_layout(), true),
        ("shipped-joint-multitenant.txt", multitenant_layout(), true),
        (
            "shipped-joint-eventsourcing.txt",
            eventsourcing_layout(),
            true,
        ),
    ];
    let write = std::env::var_os("GENOID_WRITE_GOLDEN").is_some();
    for (name, layout, joint) in cases {
        let generated = if joint {
            generate_joint(layout)
        } else {
            generate(layout)
        };
        let path = root.join(name);
        if write {
            std::fs::write(&path, generated.join("\n") + "\n").expect("write golden");
            println!("wrote {} ({} ids)", path.display(), generated.len());
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("read golden");
        let committed: Vec<&str> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        assert_eq!(committed.len(), generated.len(), "{name}: length");
        for (i, (a, b)) in generated.iter().zip(committed.iter()).enumerate() {
            assert_eq!(a, b, "{name}: line {i}");
        }
    }
}
