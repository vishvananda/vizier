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

    assert!(matches!(
        ability.spec.effects.as_slice(),
        [crate::EffectSpec::Primitive(
            crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                selection: crate::MagicCharacteristicSetSelection {
                    selector: Some(selector),
                    ..
                },
                rider: Some(vizier_content_magic::GrantedKeyword::Flying),
                ..
            }
        )] if selector.controller == Some(crate::EffectRecipient::AbilityController)
    ));
    assert_eq!(
        ability.spec.duration,
        Some(crate::EffectDuration::UntilEndOfTurn)
    );
}
