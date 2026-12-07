//! Stable identity for a resolution choice followed by a movement.
pub(super) fn hash(
    hash: &mut vizier_core::CanonicalHasher,
    selection: &crate::MagicMovementSetSelection,
    destination: crate::ZoneMoveDestination,
) {
    crate::semantic_tag::hash_extended_tag(
        hash,
        crate::semantic_tag::objects::EFFECT_CHOOSE_AND_MOVE_OBJECT,
    );
    super::hash_object_set_selector(hash, &selection.selector);
    match selection.object_owner {
        Some(owner) => {
            hash.tag(1);
            super::super::hash_effect_recipient(hash, owner);
        }
        None => hash.tag(0),
    }
    super::hash_move_target(hash, destination);
}

#[cfg(test)]
pub(in crate::hash) fn assert_returned_condition_hash_contract() {
    use vizier_core::CanonicalHasher;
    let (ast, _, _) =
        crate::compiler_land_entry_return::entry_return(Some(("Desert".to_owned(), 1)));
    let spec = crate::AbilitySpec::from_ast(&ast);
    let crate::EffectSpec::Conditional { condition, .. } = &spec.effects[1] else {
        panic!("returned-object condition");
    };
    let crate::EffectCondition::ResolutionObjectMatches(selector) = condition else {
        panic!("returned-object selector");
    };
    let mut actual = CanonicalHasher::new(b"condition-discriminator-contract");
    super::hash_effect_condition(&mut actual, condition);
    let actual = actual.finish();
    // 45 remains reserved for SourceCountAtLeast on this integration base.
    let mut legacy = CanonicalHasher::new(b"condition-discriminator-contract");
    legacy.tag(45);
    super::hash_object_set_selector(&mut legacy, selector);
    assert_ne!(actual, legacy.finish());
    let mut expected = CanonicalHasher::new(b"condition-discriminator-contract");
    expected.tag(50);
    super::hash_object_set_selector(&mut expected, selector);
    assert_eq!(actual, expected.finish());
}
