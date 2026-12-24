use crate::{PermanentType, ReminderPolicy, RulesTextRenderer, StaticControllerScope};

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
        if is_static {
            let selector = ability.static_selector.as_ref().expect("static selector");
            assert_eq!(selector.permanent_types, [PermanentType::Creature]);
            assert_eq!(
                selector.controller,
                StaticControllerScope::OpponentOfSourceController
            );
            assert_eq!(
                crate::compiler_drk_capability_tests::set_change(&compiled),
                [expected_power, 0]
            );
        } else {
            assert_eq!(
                crate::compiler_drk_capability_tests::selected_set(&compiled),
                vizier_rules::ObjectPredicate::All(vec![
                    vizier_rules::ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
                    vizier_rules::ObjectPredicate::ControlledByOpponentOf(0),
                ])
            );
            assert_eq!(
                crate::compiler_drk_capability_tests::set_change(&compiled),
                [expected_power, 0]
            );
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
    let selector = ability.static_selector.as_ref().expect("static selector");
    assert_eq!(selector.controller, StaticControllerScope::SourceController);
    assert_eq!(selector.permanent_types, [PermanentType::Creature]);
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
