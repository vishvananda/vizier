//! Tests of facts that are read of an object that left.

#[test]
fn a_departed_source_reads_what_was_attached_to_it() {
    let audit = super::tests::audit(
        "Creature — Fox Monk",
        "At the beginning of the end step, if this creature is enchanted by two or more Auras, destroy it.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

/// The host of the source is another object than the source. No reader gives
/// what that host had attached as it left.
#[test]
fn the_attachments_of_a_departed_host_are_refused() {
    let audit = super::tests::audit(
        "Artifact — Equipment",
        "Sacrifice this Equipment: Destroy all Auras attached to enchanted creature.",
    );
    assert!(audit.iter().any(|ability| !ability.refusals.is_empty()));
}
