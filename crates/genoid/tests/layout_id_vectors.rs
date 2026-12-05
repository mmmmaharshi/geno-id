use genoid::{
    conformance_layout, dbkey_layout, eventsourcing_layout, layout_id_hex, multitenant_layout,
};

#[test]
fn shipped_layout_ids_match_spec_section10_vectors() {
    assert_eq!(
        layout_id_hex(&dbkey_layout()),
        "970f3634a3a2d7d20e73dea97229e16c"
    );
    assert_eq!(
        layout_id_hex(&multitenant_layout()),
        "5589cc36b14c9601060359e29e56c6f9"
    );
    assert_eq!(
        layout_id_hex(&eventsourcing_layout()),
        "72f2bb4b350e40c653d831f79d1b6c8e"
    );
    assert_eq!(
        layout_id_hex(&conformance_layout()),
        "f46fdf6c84663208275a6da3f07d71a3"
    );
}
