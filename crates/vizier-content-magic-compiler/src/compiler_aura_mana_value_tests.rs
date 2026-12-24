pub(crate) fn enchant_mana_value_cap_is_a_typed_permanent_target() {
    use vizier_rules::ObjectPredicate as P;
    let compiled =
        crate::compiler_aura::compile_enchant_fixture("Enchant creature with mana value 2 or less");
    let crate::TargetSpecPredicate::ObjectMatching {
        domain: vizier_content_magic::TargetObjectDomain::Permanent,
        predicate: P::All(parts),
        inputs,
    } = &compiled.spec.targets[0].predicate
    else {
        panic!("expected typed Aura target");
    };
    assert!(inputs.is_empty());
    let expected = [
        P::CardTypes(crate::PermanentType::Creature.runtime_bit()),
        P::Compare {
            number: vizier_rules::ObjectNumber::ManaValue,
            comparison: vizier_rules::IntegerComparison::LessThanOrEqual,
            value: 2,
        },
    ];
    assert_eq!(parts.len(), expected.len());
    for atom in expected {
        assert!(parts.contains(&atom), "{parts:?}");
    }
}
