use crate::{AbilityAst, EffectCondition, EffectRecipient, EffectSpec};
use crate::{ReminderPolicy, RulesTextRenderer};
use crate::{build_catalog, compile_json_line, default_ruleset, ruleset_for_cards};

pub(crate) fn assert_opponent_nontoken_condition_round_trips() {
    crate::compiler_fateful_hour::tests::printed_conditions_compile_roundtrip_and_render_without_card_identity();
    conditional_modifiers_preserve_leading_and_trailing_conditions();
    crate::compiler_hellbent::tests::empty_hand_condition_lowers_to_hand_query();
    crate::compiler_hellbent::tests::empty_hand_static_activation_and_trigger_compile_and_render();
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000614","name":"Generic Bogardan Beast","layout":"normal","mana_cost":"{4}{R}","type_line":"Creature — Beast","oracle_text":"Protection from red\nThis creature gets +1/+1 as long as an opponent controls a nontoken white permanent.","colors":["R"],"keywords":["Protection"],"power":"3","toughness":"3"}"#;
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_json_line(source, &ruleset).expect("nontoken condition");
    assert!(compiled.abilities.iter().any(|ability| {
        let AbilityAst::StaticEffects { effects, .. } = &ability.ast else {
            return false;
        };
        matches!(
            effects.as_slice(),
            [EffectSpec::Conditional {
                condition: EffectCondition::ObjectSetNonEmpty(selector),
                effect,
                otherwise: None,
            }] if selector.nontoken
                && selector.controller == Some(EffectRecipient::TargetController)
                && matches!(
                    effect.as_ref(),
                    EffectSpec::StaticPowerToughness {
                        power: 1,
                        toughness: 1,
                        ..
                    }
                )
        )
    }));
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
    let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
    let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("rules text");
    assert_eq!(
        rendered,
        "Protection from red\nThis creature gets +1/+1 as long as an opponent controls a nontoken white permanent."
    );
}

pub(crate) fn compiles_equipment_gate() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000615","name":"Generic Equipment Trainer","layout":"normal","mana_cost":"{R}{W}","type_line":"Creature — Human Soldier Ally","oracle_text":"Other creatures you control get +1/+0 as long as you control an Equipment.","power":"3","toughness":"2"}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_json_line(source, &ruleset).expect("compile");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let face = catalog.face(catalog.cards[0].default_face).expect("face");
    let ability = catalog.ability(face.abilities[0]).expect("static ability");
    assert_eq!(format!("{:?}", ability.kind), "Static");
    assert_eq!(ability.static_contributions.len(), 1);
    let contribution = &ability.static_contributions[0];
    let condition = contribution
        .condition
        .as_ref()
        .expect("Equipment gate condition");
    assert_eq!(
        condition.predicate.card_types,
        vec![
            catalog
                .registries
                .card_types
                .id_for("Artifact")
                .expect("artifact card type")
        ]
    );
    assert_eq!(
        condition.predicate.required_subtypes,
        vec![
            catalog
                .registries
                .subtypes
                .id_for("Equipment")
                .expect("equipment subtype")
        ]
    );
    let program = catalog
        .program(contribution.program)
        .expect("static program");
    assert!(
        crate::decode_static_operations(program).is_ok(),
        "decode static program: {:?}",
        crate::decode_static_operations(program)
    );
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::Standard).render_card(catalog.cards[0].id);
    assert!(
        rendered.errors.is_empty(),
        "render errors: {:?}",
        rendered.errors
    );
    assert_eq!(
        rendered.plain_text(&catalog).expect("render"),
        "Other creatures you control get +1/+0 as long as you control an Equipment."
    );
}

#[test]
fn conditional_modifiers_preserve_leading_and_trailing_conditions() {
    let ruleset = default_ruleset().expect("ruleset");
    for text in [
        "As long as you control a Dragon, this creature has flying.",
        "This creature has flying as long as you control a Dragon.",
        "As long as you control an enchantment, this creature gets +1/+1 and has lifelink.",
        "This creature gets +1/+1 and has lifelink as long as you control an enchantment.",
        "As long as you control a Faerie, this creature gets +1/+1 and has flying.",
        "This creature gets +1/+1 and has flying as long as you control a Faerie.",
        "As long as you control a Giant, this creature gets +1/+1 and has first strike.",
        "This creature gets +1/+1 and has first strike as long as you control a Giant.",
        "As long as you control an artifact, all white creatures get +1/+1.",
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000616",
            "name": "Generic Conditional Modifier",
            "layout": "normal",
            "mana_cost": "{1}{R}",
            "type_line": "Creature — Human",
            "power": "2", "toughness": "2",
            "oracle_text": text,
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect(text);
        let linked =
            ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
        let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{text}: {:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).expect("rules text"), text);
    }
}

pub(crate) fn assert_conditional_modifier_word_order_round_trips_without_card_identity() {
    let base = default_ruleset().expect("ruleset");
    for (condition, modifier) in [
        ("you control an artifact", "gets +1/+0 and has deathtouch"),
        ("you control an artifact", "gets +2/+0 and has flying"),
        ("you control an artifact", "gets +1/+0 and has haste"),
        ("you control an artifact", "gets +2/+0 and has trample"),
        ("you control a Beast", "gets +2/+2 and has trample"),
        ("you control a Bird", "gets +2/+2 and has flying"),
        ("you control a Mountain", "has menace"),
        ("an opponent controls an Island", "gets +0/+1"),
    ] {
        for text in [
            format!("As long as {condition}, this creature {modifier}."),
            format!("This creature {modifier} as long as {condition}."),
        ] {
            assert_conditional_modifier_round_trip(&base, &text);
        }
    }
    assert_conditional_modifier_round_trip(
        &base,
        "As long as you control an artifact, all white creatures get +1/+1.",
    );
}

fn assert_conditional_modifier_round_trip(base: &vizier_rules::Ruleset, text: &str) {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000616",
        "name": "Generic Conditional Modifier",
        "layout": "normal",
        "type_line": "Creature — Human",
        "power": "2",
        "toughness": "4",
        "oracle_text": text,
    });
    let compiled = compile_json_line(&source.to_string(), base).expect("compile");
    let linked = ruleset_for_cards(base, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
    let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("render");
    assert_eq!(rendered, text);
}

#[test]
fn printed_akawalli_group_keeps_both_descend_thresholds_and_renders() {
    let text = "Descend 4 — As long as there are four or more permanent cards in your graveyard, Akawalli gets +2/+2 and has trample.\nDescend 8 — As long as there are eight or more permanent cards in your graveyard, Akawalli gets an additional +2/+2 and can't be blocked by more than one creature.";
    let source = serde_json::json!({
        "oracle_id": "0679dcef-e1c3-4739-a769-18a4ffdcfde7",
        "name": "Akawalli, the Seething Tower", "layout": "normal",
        "mana_cost": "{1}{B}{G}", "type_line": "Legendary Creature — Fungus",
        "power": "3", "toughness": "3", "oracle_text": text, "keywords": ["Descend"]
    })
    .to_string();
    let rules = default_ruleset().unwrap();
    let mut compiled = compile_json_line(&source, &rules).unwrap();
    crate::card_syntax_evidence::draft(std::slice::from_ref(&compiled), &rules)
        .expect("printed Akawalli passes isolated syntax evidence admission");
    for ability in &mut compiled.abilities {
        ability.source.clear();
    }
    let linked = ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = build_catalog(vec![compiled], &linked).unwrap();
    let face = catalog.face(catalog.cards[0].default_face).unwrap();
    let contributions = face
        .abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .flat_map(|ability| ability.static_contributions.iter())
        .collect::<Vec<_>>();
    assert_eq!(contributions.len(), 2);
    let second = contributions.iter().find(|contribution| {
        contribution.condition.as_ref().is_some_and(|condition| matches!(condition.quantifier,
            vizier_content_magic::PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(8)))
    }).expect("Descend 8 contribution");
    let program = catalog.program(second.program).unwrap();
    assert!(matches!(
        crate::decode_static_operations(program).unwrap().as_slice(),
        [
            vizier_content_magic::StaticOperation::ModifyPowerToughness {
                power: 2,
                toughness: 2,
                keyword: None
            },
            vizier_content_magic::StaticOperation::CantBeBlockedByMoreThanOne
        ]
    ));
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::Standard).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).unwrap(), text);
}
