use crate::{
    AbilityAst, EffectRecipient, EffectSpec, PermanentType, ReminderPolicy, RulesTextRenderer,
    StaticControllerScope,
};

pub(crate) fn opponents_creature_modifiers_compile_and_render_from_typed_selectors() {
    for (index, oracle_text, expected_power, is_static) in [
        (1, "Creatures your opponents control get -1/-0.", -1, true),
        (
            2,
            "Creatures your opponents control get -2/-0 until end of turn.",
            -2,
            false,
        ),
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-0000000008{index:02}","name":"Generic Opposition Modifier","layout":"normal","mana_cost":"{{2}}{{U}}","type_line":"{}","oracle_text":"{oracle_text}"}}"#,
            if is_static { "Enchantment" } else { "Instant" },
        );
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source, &ruleset).expect("opponent modifier");
        let [ability] = compiled.abilities.as_slice() else {
            panic!("one modifier ability");
        };
        match &ability.ast {
            AbilityAst::StaticEffects { effects, .. } if is_static => {
                let [
                    EffectSpec::StaticPowerToughness {
                        power,
                        toughness,
                        selector,
                        keyword: None,
                    },
                ] = effects.as_slice()
                else {
                    panic!("static power/toughness modifier");
                };
                assert_eq!((*power, *toughness), (expected_power, 0));
                assert_eq!(selector.permanent_types, [PermanentType::Creature]);
                assert_eq!(
                    selector.controller,
                    StaticControllerScope::OpponentOfSourceController
                );
            }
            AbilityAst::SpellEffects(spec) if !is_static => {
                let [
                    EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                        changes:
                            crate::CharacteristicValues {
                                values: [power, toughness],
                                keys: std::marker::PhantomData,
                            },
                        selection:
                            crate::MagicCharacteristicSetSelection {
                                selector: Some(selector),
                                ..
                            },
                        ..
                    }),
                ] = spec.effects.as_slice()
                else {
                    panic!("temporary object-set modifier");
                };
                assert_eq!(power, &crate::NumberExpr::Constant(expected_power));
                assert_eq!(toughness, &crate::NumberExpr::Constant(0));
                assert_eq!(selector.permanent_types, [PermanentType::Creature]);
                assert_eq!(
                    selector.controller,
                    Some(EffectRecipient::OpponentsOfAbilityController)
                );
            }
            _ => panic!("wrong modifier ability"),
        }
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked modifier ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("modifier catalog");
        let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("opponent modifier rules text");
        assert_eq!(rendered, oracle_text);
    }
}

pub(crate) fn your_creatures_is_not_opponents_creatures() {
    let ability = crate::compiler_static_power_toughness::compile_static_fixture(
        "Untapped creatures you control get -1/-0.",
        "Enchantment",
    );
    let AbilityAst::StaticEffects { effects, .. } = &ability.ast else {
        panic!("static modifier");
    };
    let [EffectSpec::StaticPowerToughness { selector, .. }] = effects.as_slice() else {
        panic!("static power/toughness modifier");
    };
    assert_eq!(selector.controller, StaticControllerScope::SourceController);
}

#[test]
fn controller_scopes_have_distinct_artifact_and_hash_meanings() {
    use crate::{
        compile_cardpack_artifact, compile_json_line, default_ruleset, draft_evidence,
        encode_cardpack, load_cardpack,
    };
    crate::compiler::spell_sequence::opponent_tests::verify();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"7194cf15-69fc-46f0-987a-2cea8b498f50","name":"Curse of Death's Hold","layout":"normal","type_line":"Enchantment — Aura Curse","mana_cost":"{3}{B}{B}","oracle_text":"Enchant player\nCreatures enchanted player controls get -1/-1."}"#;
    let card = compile_json_line(source, &ruleset).expect("controller modifier");
    let evidence = draft_evidence(&[card]).expect("evidence");
    let bytes = compile_cardpack_artifact(source, &evidence).expect("artifact");
    let loaded = load_cardpack(&bytes).expect("load artifact");
    assert_eq!(encode_cardpack(&loaded).expect("re-encode"), bytes);

    let mut other = loaded.catalog.clone();
    let contribution = other
        .abilities
        .iter_mut()
        .find_map(|ability| ability.static_contributions.first_mut())
        .expect("static modifier");
    assert_eq!(
        contribution.selector.controller,
        StaticControllerScope::EnchantedPlayer
    );
    contribution.selector.controller = StaticControllerScope::OpponentOfSourceController;
    assert_ne!(loaded.catalog.canonical_hash(), other.canonical_hash());
}
