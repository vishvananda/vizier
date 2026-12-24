use crate::{compile_json_line, default_ruleset};

fn assert_assigned_aura_compiles(name: &str, oracle_id: &str, mana_cost: &str, oracle_text: &str) {
    let source = serde_json::json!({
        "oracle_id": oracle_id,
        "name": name,
        "layout": "normal",
        "mana_cost": mana_cost,
        "type_line": "Enchantment — Aura",
        "oracle_text": oracle_text,
        "keywords": ["Enchant"]
    })
    .to_string();
    let ruleset = default_ruleset().expect("default ruleset");
    let compiled = compile_json_line(&source, &ruleset)
        .unwrap_or_else(|coverage| panic!("{name} did not compile: {coverage:#?}"));
    assert!(
        !compiled.abilities.is_empty(),
        "{name} compiled no abilities"
    );
    crate::compiler::assert_packet_artifact_round_trip(&source);
}

pub(crate) fn imprison_oracle_compiles_and_renders() {
    let source = serde_json::json!({
        "oracle_id": "632de66b-2314-4299-847c-16a84bf9121f",
        "name": "Imprison",
        "layout": "normal",
        "mana_cost": "{B}",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant creature\nWhenever a player activates an ability of enchanted creature with {T} in its activation cost that isn't a mana ability, you may pay {1}. If you do, counter that ability. If you don't, destroy this Aura.\nWhenever enchanted creature attacks or blocks, you may pay {1}. If you do, tap the creature, remove it from combat, and creatures it was blocking that had become blocked by only that creature this combat become unblocked. If you don't, destroy this Aura.",
        "keywords": ["Enchant"]
    })
    .to_string();
    let ruleset = default_ruleset().expect("default ruleset");
    let card_source: crate::CardSource = serde_json::from_str(&source).unwrap();
    let parser = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = parser.compile_with_path(&card_source, &ruleset);
    assert_eq!(
        path,
        crate::oracle_node::CompilePath::Node,
        "{:?}",
        parser.audit_nodes(&card_source)
    );
    let compiled = result.expect("Imprison Oracle text");
    crate::compiler::assert_packet_artifact_round_trip(&source);

    let activation =
        compiled
            .abilities
            .iter()
            .find(|ability| {
                ability.spec.trigger.as_ref().is_some_and(|trigger| {
                    trigger.event == crate::TriggerEventKind::AbilityActivated
                })
            })
            .expect("activation ability");
    let activation_trigger = activation
        .spec
        .trigger
        .as_ref()
        .expect("activation trigger");
    assert_eq!(
        activation_trigger.event,
        crate::TriggerEventKind::AbilityActivated
    );
    assert_eq!(
        activation_trigger.activation_cost_filter,
        crate::TriggerActivationCostFilter::TapsSource
    );
    assert_eq!(
        activation_trigger.activation_kind_filter,
        crate::TriggerActivationKindFilter::NonMana
    );
    assert_eq!(
        activation_trigger.subject,
        crate::TriggerSubject::AttachedObject
    );
    assert_eq!(
        activation
            .program
            .parameters
            .iter()
            .map(|parameter| parameter.value_type)
            .collect::<Vec<_>>(),
        [
            vizier_rules::ValueType::Player,
            vizier_rules::ValueType::Object
        ]
    );
    assert!(
        activation
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::CounterStackObject,
                    ..
                }
            ))
    );
    assert!(
        activation
            .payment_alternate_program
            .as_ref()
            .is_some_and(|program| {
                program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        vizier_rules::Operation::ApplyAction {
                            kind: vizier_rules::ActionKind::DestroyObject,
                            ..
                        }
                    )
                })
            })
    );

    let combat =
        compiled
            .abilities
            .iter()
            .find(|ability| {
                ability.spec.trigger.as_ref().is_some_and(|trigger| {
                    trigger.event == crate::TriggerEventKind::AttackersDeclared
                })
            })
            .expect("combat ability");
    let combat_trigger = combat.spec.trigger.as_ref().expect("combat trigger");
    assert_eq!(
        combat_trigger.event,
        crate::TriggerEventKind::AttackersDeclared
    );
    assert_eq!(
        combat_trigger.additional_events,
        [crate::TriggerEventKind::BecomesBlocking]
    );
    assert_eq!(
        combat_trigger.subject,
        crate::TriggerSubject::AttachedObject
    );
    assert!(combat.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::Select {
            selector: vizier_rules::SelectorKind::ObjectsInSetBlockedOnlyByObjectThisCombat,
            ..
        }
    )));
    assert_eq!(
        combat
            .program
            .operations
            .iter()
            .filter(|operation| matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::ChangeCombatMembership,
                    ..
                }
            ))
            .count(),
        2
    );
    for ability in [activation, combat] {
        let payment = ability.spec.resolution_payment.as_ref().unwrap();
        assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
        assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
        assert_eq!(
            payment.cost,
            crate::ResolutionPaymentCostSpec::Fixed(crate::ManaCostExpr {
                symbols: vec![crate::ManaSymbol::Generic(1)],
            })
        );
        assert!(ability.payment_alternate_program.is_some());
    }
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    for expected in [
        vizier_content_magic::attached_trigger_programs::counter_activated_ability(),
        vizier_content_magic::attached_trigger_programs::remove_attached_combatant(),
    ] {
        assert!(
            catalog
                .abilities
                .iter()
                .filter_map(|ability| ability.programs.resolution)
                .filter_map(|id| catalog.program(id))
                .any(|program| *program == expected)
        );
    }
}

pub(crate) fn quiet_disrepair_oracle_compiles_and_renders() {
    assert_assigned_aura_compiles(
        "Quiet Disrepair",
        "311666bf-705b-4f78-a0b3-0d5bf46db205",
        "{1}{G}",
        "Enchant artifact or enchantment\nAt the beginning of your upkeep, choose one —\n• Destroy enchanted permanent.\n• You gain 2 life.",
    );
}

pub(crate) fn paroxysm_oracle_compiles_and_renders() {
    assert_assigned_aura_compiles(
        "Paroxysm",
        "f00dd41d-4b11-491a-9e7b-12245092ab77",
        "{1}{R}",
        "Enchant creature\nAt the beginning of the upkeep of enchanted creature's controller, that player reveals the top card of their library. If that card is a land card, destroy that creature. Otherwise, it gets +3/+3 until end of turn.",
    );
}

pub(crate) fn artificers_hex_oracle_compiles_and_renders() {
    assert_assigned_aura_compiles(
        "Artificer's Hex",
        "d14d9f44-9cff-4a11-be86-0cea5fe9b551",
        "{B}",
        "Enchant Equipment\nAt the beginning of your upkeep, if enchanted Equipment is attached to a creature, destroy that creature.",
    );
}

pub(crate) fn generic_shapes_round_trip_and_reject_changed_subjects() {
    let reveal = "Enchant creature\nAt the beginning of the upkeep of enchanted creature's controller, that player reveals the top card of their library. If that card is a land card, destroy that creature. Otherwise, it gets +3/+3 until end of turn.";
    let modal = "Enchant artifact or enchantment\nAt the beginning of your upkeep, choose one —\n• Destroy enchanted permanent.\n• You gain 2 life.";
    for amount in [1, 4, 7] {
        assert_assigned_aura_compiles(
            "Generic Reveal Aura",
            "00000000-0000-4000-8000-00000000af19",
            "{R}",
            &reveal.replace("+3/+3", &format!("+{amount}/+{}", amount + 1)),
        );
        assert_assigned_aura_compiles(
            "Generic Modal Aura",
            "00000000-0000-4000-8000-00000000af19",
            "{G}",
            &modal.replace("2 life", &format!("{amount} life")),
        );
    }
    let ruleset = default_ruleset().unwrap();
    for text in [
        reveal.replace("enchanted creature's", "equipped creature's"),
        reveal.replace("destroy that creature", "destroy this creature"),
        reveal.replace("Otherwise, it", "Otherwise, this creature"),
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000af19", "name":"Generic Refused Aura", "layout":"normal", "type_line":"Enchantment — Aura", "oracle_text":text}).to_string();
        assert!(compile_json_line(&source, &ruleset).is_err(), "{text}");
    }
}
