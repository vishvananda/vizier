use super::*;

#[test]
fn colored_zone_predicate_uses_a_distinct_hash_discriminator() {
    super::trigger_capture::tests::replicate_hash_preserves_mana_and_commits_energy_quantity();
    super::activation_conditions::tests::attached_white_activation_condition_has_its_own_hash_encoding();
    crate::optional_discard_followup::tests::optional_program_preserves_discard_guard_and_refuses_mutations();
    crate::cipher_program::tests::encoding_keeps_the_prefix_and_allocates_a_distinct_continuation();
    crate::cipher_program::tests::cipher_decoders_refuse_cast_copy_as_encoding_and_missing_capabilities();
    crate::cipher_program::tests::encoding_preserves_nested_choices_and_refuses_exhausted_slots();
    crate::dungeon::tests::assert_dungeon_contract();
    let predicate = TargetPredicate::SourceControllerZoneCardsWithColors {
        zone: AbilityZone::Any,
        card_types: Vec::new(),
        colors: vec![ManaColor::White, ManaColor::Black],
    };
    let mut actual = CanonicalHasher::new(b"target-predicate-discriminators");
    hash_target_predicate(&mut actual, &predicate);
    let actual = actual.finish();

    // The catalog assigns 33 to colored zone cards. Tag 28 belongs to
    // ObjectNumericComparison even when its trailing payload differs.
    for tag in [28, 33] {
        let mut encoded = CanonicalHasher::new(b"target-predicate-discriminators");
        encoded.tag(tag);
        encoded.tag(1); // AbilityZone::Any
        encoded.u64(0); // Required card types
        encoded.u64(2); // Colors
        encoded.tag(1); // White
        encoded.tag(3); // Black
        assert_eq!(actual == encoded.finish(), tag == 33);
    }
}
