//! A stack target must inspect all of the spell's card types.
#[test]
fn noncreature_spell_excludes_artifact_creature_spells() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "artifact",
            include_bytes!("testdata/noncreature-spell-artifact.mtg"),
            include_str!("testdata/noncreature-spell-artifact.check"),
        ),
        (
            "artifact creature",
            include_bytes!("testdata/noncreature-spell-artifact-creature.mtg"),
            include_str!("testdata/noncreature-spell-artifact-creature.check"),
        ),
    ]);
}
