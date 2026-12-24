pub(crate) fn enchant_nonbasic_land_reuses_the_typed_nonbasic_land_predicate() {
    use vizier_rules::ObjectPredicate as P;
    let compiled = crate::compiler_aura::compile_enchant_fixture("Enchant nonbasic land");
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
        P::CardTypes(crate::PermanentType::Land.runtime_bit()),
        P::Not(Box::new(P::Supertype(
            crate::Supertype::Basic.runtime_tag(),
        ))),
    ];
    assert_eq!(parts.len(), expected.len());
    for atom in expected {
        assert!(parts.contains(&atom), "{parts:?}");
    }
}
