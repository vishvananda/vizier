//! Reviewed compiler profile and the stable core with directed attack requirements.
pub(super) fn supports_stable_extension(
    pack: &crate::CardPack,
) -> Result<bool, super::CombatAnalysisError> {
    super::supports_stable_extension(pack, vizier_rules::ActionKind::RequireAttackAtPlayer, &[])
}

#[cfg(test)]
pub(super) fn check_artifact_profiles() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000f508","name":"Generic Directed Profile","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"1","toughness":"1","oracle_text":"When this creature enters, target creature attacks target opponent this turn if able."}"#;
    let pack = crate::game::test_support::oracle_fixture_pack(source);
    super::validate(&pack).unwrap();
    super::validate_declared(
        &pack,
        &pack.catalog().cards.iter().map(|card| card.id).collect(),
    )
    .unwrap();
    let mut unrelated = pack.ruleset().to_builder();
    unrelated.provide_capability(vizier_rules::Capability::CoreAction(
        vizier_rules::ActionKind::WarpExileSource,
    ));
    let unrelated = crate::CardPack::from_compiled_catalog(
        pack.catalog().clone(),
        unrelated.freeze().unwrap(),
        pack.canonical_hash(),
    )
    .unwrap();
    assert!(super::validate(&unrelated).is_err());
}
