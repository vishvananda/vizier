//! Reductions that count something of the object that an ability targets.

#[test]
fn an_equip_reduction_reads_the_counters_of_its_target() {
    let audit = super::tests::audit(
        "Artifact — Equipment",
        "Equipped creature gets +2/+1.\nEquip {3}. This ability costs {1} less to activate for each +1/+1 counter on the creature it targets.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}
