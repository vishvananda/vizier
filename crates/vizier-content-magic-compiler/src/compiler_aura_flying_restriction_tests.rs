pub(crate) fn enchant_creature_without_flying_keeps_the_exclusion_in_the_typed_target() {
    use vizier_rules::ObjectPredicate as P;
    let compiled = crate::compiler_aura::compile_enchant_fixture("Enchant creature without flying");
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
        P::Not(Box::new(P::Keyword(
            crate::GrantedKeyword::Flying.runtime_tag(),
        ))),
    ];
    assert_eq!(parts.len(), expected.len());
    for atom in expected {
        assert!(parts.contains(&atom), "{parts:?}");
    }
}
