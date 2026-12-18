//! Signed persistent registry tests, including tamper detection.

use std::sync::Arc;

use genoid::{
    dbkey_layout, layout_signature, verify_layout_signature, Constraint, FieldType, FileStore,
    MemoryStore, PersistentLayoutRegistry, V8Field,
};

#[test]
fn register_sign_verify_and_reopen() {
    let key = [3u8; 32];
    let store = Arc::new(MemoryStore::new());
    let layout = dbkey_layout();
    let id = {
        let reg = PersistentLayoutRegistry::new(store.clone(), key).unwrap();
        let id = reg.register(layout.clone()).unwrap();
        assert_eq!(reg.len(), 1);
        assert!(reg.verify_all().is_ok());
        let sig = reg.signature_of(&id).unwrap();
        assert!(verify_layout_signature(&layout, &key, &sig));
        assert!(!verify_layout_signature(&layout, &[4u8; 32], &sig));
        id
    };

    let reopened = PersistentLayoutRegistry::new(store.clone(), key).unwrap();
    assert_eq!(reopened.len(), 1);
    assert_eq!(reopened.id_of("dbkey"), Some(id));
    assert!(reopened.get_by_name("dbkey").is_some());
    assert!(reopened.get_by_id(&id).is_some());

    // Idempotent re-registration.
    assert_eq!(reopened.register(layout.clone()).unwrap(), id);
    assert_eq!(reopened.len(), 1);
}

#[test]
fn wrong_key_fails_load() {
    let store = Arc::new(MemoryStore::new());
    let reg = PersistentLayoutRegistry::new(store.clone(), [1u8; 32]).unwrap();
    reg.register(dbkey_layout()).unwrap();
    assert!(PersistentLayoutRegistry::new(store.clone(), [1u8; 32]).is_ok());
    assert!(PersistentLayoutRegistry::new(store, [2u8; 32]).is_err());
}

#[test]
fn tampered_bytes_fail_load() {
    let key = [5u8; 32];
    let store = Arc::new(MemoryStore::new());
    let reg = PersistentLayoutRegistry::new(store.clone(), key).unwrap();
    reg.register(dbkey_layout()).unwrap();
    let snapshot = store.snapshot().expect("persisted bytes");
    assert!(snapshot.len() > 64);

    // Flip a byte inside the encoded declaration (the layout name lives there).
    let name_at = snapshot
        .windows(5)
        .position(|w| w == b"dbkey")
        .expect("layout name in state");
    for pos in [name_at, name_at + 2, snapshot.len() / 2, snapshot.len() - 1] {
        let mut tampered = snapshot.clone();
        tampered[pos] ^= 1;
        let bad = MemoryStore::from_snapshot(Some(tampered));
        assert!(
            PersistentLayoutRegistry::new(bad, key).is_err(),
            "flip at {pos} must be detected"
        );
    }

    // Truncation and garbage are load errors, never repairs.
    let truncated = MemoryStore::from_snapshot(Some(snapshot[..snapshot.len() - 3].to_vec()));
    assert!(PersistentLayoutRegistry::new(truncated, key).is_err());
    let garbage = MemoryStore::from_snapshot(Some(vec![9u8; 32]));
    assert!(PersistentLayoutRegistry::new(garbage, key).is_err());
}

#[test]
fn name_collision_is_rejected_and_persistence_unchanged() {
    let key = [6u8; 32];
    let store = Arc::new(MemoryStore::new());
    let reg = PersistentLayoutRegistry::new(store.clone(), key).unwrap();
    reg.register(dbkey_layout()).unwrap();

    let other = {
        let fields = vec![
            V8Field {
                name: "timestamp".into(),
                start: 0,
                length: 48,
                ftype: FieldType::TimestampMs,
                constraint: None,
                value: None,
            },
            V8Field {
                name: "shard".into(),
                start: 53,
                length: 7,
                ftype: FieldType::Shard,
                constraint: Some(Constraint {
                    allowed: Some(vec![1, 2, 3, 4, 5]),
                    ..Default::default()
                }),
                value: None,
            },
        ];
        genoid::complete_layout("dbkey", fields)
    };
    assert!(reg.register(other).is_err());
    assert_eq!(reg.len(), 1);

    let reopened = PersistentLayoutRegistry::new(store, key).unwrap();
    assert_eq!(reopened.len(), 1);
    assert!(reopened.verify_all().is_ok());
}

#[test]
fn file_store_roundtrip() {
    let dir = std::env::temp_dir().join(format!("genoid-reg-{}", std::process::id()));
    let path = dir.join("registry.bin");
    let _ = std::fs::remove_dir_all(&dir);
    let key = [8u8; 32];
    let layout = dbkey_layout();
    let id = {
        let reg = PersistentLayoutRegistry::new(FileStore::new(path.clone()), key).unwrap();
        reg.register(layout.clone()).unwrap()
    };
    let reopened = PersistentLayoutRegistry::new(FileStore::new(path.clone()), key).unwrap();
    assert_eq!(reopened.id_of("dbkey"), Some(id));
    assert_eq!(reopened.get_by_name("dbkey"), Some(layout));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn signature_covers_the_whole_declaration() {
    let key = [9u8; 32];
    let layout = dbkey_layout();
    let sig = layout_signature(&layout, &key);
    assert!(verify_layout_signature(&layout, &key, &sig));

    let mut changed = layout.clone();
    changed.fields[1].start = 53;
    // The moved shard overlaps the completed filler, so re-complete first.
    let changed = genoid::complete_layout(
        "dbkey",
        changed
            .fields
            .into_iter()
            .filter(|f| !f.name.starts_with("rand_"))
            .collect(),
    );
    assert!(!verify_layout_signature(&changed, &key, &sig));
}

#[test]
fn every_single_byte_tamper_fails_load() {
    let key = [9u8; 32];
    let store = Arc::new(MemoryStore::new());
    {
        let reg = PersistentLayoutRegistry::new(store.clone(), key).unwrap();
        reg.register(dbkey_layout()).unwrap();
        reg.register(genoid::multitenant_layout()).unwrap();
    }
    let snapshot = store.snapshot().expect("persisted bytes");
    assert!(snapshot.len() > 128);
    for pos in 0..snapshot.len() {
        let mut tampered = snapshot.clone();
        tampered[pos] ^= 0xFF;
        let bad = MemoryStore::from_snapshot(Some(tampered));
        assert!(
            PersistentLayoutRegistry::new(bad, key).is_err(),
            "flip at {pos} must be detected"
        );
    }
}

#[test]
fn every_truncation_fails_load() {
    let key = [10u8; 32];
    let store = Arc::new(MemoryStore::new());
    {
        let reg = PersistentLayoutRegistry::new(store.clone(), key).unwrap();
        reg.register(dbkey_layout()).unwrap();
    }
    let snapshot = store.snapshot().expect("persisted bytes");
    for cut in 0..snapshot.len() {
        let bad = MemoryStore::from_snapshot(Some(snapshot[..cut].to_vec()));
        assert!(
            PersistentLayoutRegistry::new(bad, key).is_err(),
            "truncation at {cut} must be detected"
        );
    }
}

#[test]
fn empty_registry_state_is_rejected() {
    let key = [11u8; 32];
    let empty = MemoryStore::from_snapshot(Some(Vec::new()));
    assert!(PersistentLayoutRegistry::new(empty, key).is_err());
}
