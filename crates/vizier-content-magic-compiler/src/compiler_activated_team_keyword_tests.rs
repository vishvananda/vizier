use crate::default_ruleset;

const STORMCALLER_ABILITY: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000088","name":"Generic Stormcaller Enchantment","layout":"normal","mana_cost":"{2}{W}{U}","type_line":"Enchantment","oracle_text":"Sacrifice this enchantment: Creatures you control gain flying until end of turn."}"#;

pub(crate) fn sacrifice_source_grants_flying_to_controlled_creatures() {
    let compiled =
        crate::compile_oracle_fixture(STORMCALLER_ABILITY, &default_ruleset().expect("ruleset"))
            .expect("sacrifice source flying grant");
    let ability = compiled
        .abilities
        .iter()
        .find(|ability| ability.spec.activation.is_some())
        .expect("activated ability");

    // Node lowering: the creatures its controller controls as it resolves
    // gain flying.
    assert_eq!(
        ability.spec.activation.as_ref().unwrap().source_disposition,
        crate::ActivationSourceDisposition::Sacrifice
    );
    assert_eq!(
        crate::compiler_drk_capability_tests::selected_set(&compiled),
        vizier_rules::ObjectPredicate::All(vec![
            vizier_rules::ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit()),
            vizier_rules::ObjectPredicate::ControlledBy(0),
        ])
    );
    assert_eq!(
        ability.keywords,
        [vizier_content_magic::GrantedKeyword::Flying]
    );
}
