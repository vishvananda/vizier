//! Preserve two intrinsic Ingest abilities on a single creature.

#[test]
fn two_inherent_ingest_instances_trigger_independently() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "ingest-independent-instances-migration-original",
        include_bytes!("testdata/ingest-independent-instances-migration-original.mtg").as_slice(),
        include_str!("testdata/ingest-independent-instances-migration-original.check"),
    )]);
}
