//! Tests of a set whose objects share a quality or have exactly the same one.

#[test]
fn a_static_bonus_reads_a_color_that_each_creature_has() {
    let audit = super::tests::audit(
        "Enchantment",
        "Nonartifact creatures get +2/+2 as long as they all share a color.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}
