use vizier_rules::{ActionKind, ObjectPredicate, Operation, QueryKind};

use crate::{
    ActivationTiming, CounterKind, GrantedKeyword, ManaColor, TargetSpecPredicate,
    TriggerEventKind, TriggerSubject, default_ruleset,
};

pub(crate) fn assert_assigned_ice_cards_reach_typed_compiler() {
    let sources = [
        r#"{"oracle_id":"40c3007a-be6c-4400-9139-12b9ca098ac4","name":"Shyft","layout":"normal","mana_cost":"{4}{U}","type_line":"Creature — Shapeshifter","oracle_text":"At the beginning of your upkeep, you may have this creature become the color or colors of your choice. (This effect lasts indefinitely.)","power":"4","toughness":"2","collector_number":"96"}"#,
        r#"{"oracle_id":"16d0aea2-4ca4-4a9d-8674-2863e085f514","name":"Chaos Lord","layout":"normal","mana_cost":"{4}{R}{R}{R}","type_line":"Creature — Human","oracle_text":"First strike\nAt the beginning of your upkeep, target opponent gains control of this creature if the number of permanents is even.\nThis creature can attack as though it had haste unless it entered this turn.","power":"7","toughness":"7","keywords":["First strike"]}"#,
        r#"{"oracle_id":"728e2960-1d85-4b3f-8b5b-915f9b9ffd2f","name":"Chaos Moon","layout":"normal","mana_cost":"{3}{R}","type_line":"Enchantment","oracle_text":"At the beginning of each upkeep, count the number of permanents. If the number is odd, until end of turn, red creatures get +1/+1 and whenever a player taps a Mountain for mana, that player adds an additional {R}. If the number is even, until end of turn, red creatures get -1/-1 and if a player taps a Mountain for mana, that Mountain produces colorless mana instead of any other type."}"#,
        r#"{"oracle_id":"b6756608-a618-4e26-a090-ea8fc992def1","name":"Game of Chaos","layout":"normal","mana_cost":"{R}{R}{R}","type_line":"Sorcery","oracle_text":"Flip a coin. If you win the flip, you gain 1 life and target opponent loses 1 life, and you decide whether to flip again. If you lose the flip, you lose 1 life and that opponent gains 1 life, and that player decides whether to flip again. Double the life stakes with each flip.","keywords":["Double"]}"#,
    ];
    let ruleset = crate::default_ruleset().expect("ruleset");
    let cards = sources
        .iter()
        .map(|source| {
            crate::compile_oracle_fixture(source, &ruleset).expect("assigned ICE card compiles")
        })
        .collect::<Vec<_>>();
    let card_ruleset = crate::ruleset_for_cards(&ruleset, &cards).expect("assigned card ruleset");
    let catalog = crate::build_catalog(cards, &card_ruleset).expect("assigned card catalog");
    for (oracle_id, expected) in [
        (
            "40c3007a-be6c-4400-9139-12b9ca098ac4",
            "At the beginning of your upkeep, you may have this creature become the color or colors of your choice.",
        ),
        (
            "16d0aea2-4ca4-4a9d-8674-2863e085f514",
            "First strike\nAt the beginning of your upkeep, target opponent gains control of this creature if the number of permanents is even.\nThis creature can attack as though it had haste unless it entered this turn.",
        ),
        (
            "728e2960-1d85-4b3f-8b5b-915f9b9ffd2f",
            "At the beginning of each upkeep, count the number of permanents. If the number is odd, until end of turn, red creatures get +1/+1 and whenever a player taps a Mountain for mana, that player adds an additional {R}. If the number is even, until end of turn, red creatures get -1/-1 and if a player taps a Mountain for mana, that Mountain produces colorless mana instead of any other type.",
        ),
        (
            "b6756608-a618-4e26-a090-ea8fc992def1",
            "Flip a coin. If you win the flip, you gain 1 life and target opponent loses 1 life, and you decide whether to flip again. If you lose the flip, you lose 1 life and that opponent gains 1 life, and that player decides whether to flip again. Double the life stakes with each flip.",
        ),
    ] {
        let card_id = catalog
            .id_for_oracle(oracle_id)
            .expect("assigned card identity");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(card_id);
        assert!(report.is_complete(), "{oracle_id}: {:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("assigned rules text"),
            expected,
            "{oracle_id}"
        );
    }
}

pub(crate) fn assert_snowman_combat_blocking_and_prevention_contracts() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000901",
        "name": "Generic Blocking Snowman",
        "layout": "normal",
        "mana_cost": "{3}{R}",
        "type_line": "Creature — Goblin",
        "oracle_text": "Whenever this creature blocks, prevent all combat damage that would be dealt to and dealt by it this turn.\n{T}: This creature deals 1 damage to target creature it's blocking.",
        "power": "1",
        "toughness": "1",
    })
    .to_string();
    let card = crate::compile_oracle_fixture(&source, &default_ruleset().expect("ruleset"))
        .expect("blocking prevention card");
    let trigger = card
        .abilities
        .iter()
        .find(|ability| {
            ability
                .spec
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.event == TriggerEventKind::BecomesBlocking)
        })
        .expect("blocking prevention trigger");
    assert_eq!(
        trigger.spec.trigger.as_ref().unwrap().subject,
        TriggerSubject::Source
    );
    assert!(trigger.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::CreateObjectCombatDamagePrevention,
            ..
        }
    )));
    // A mandatory prevention never reaches the optional action, whose sole
    // reader opens the may-resolution choice.
    assert!(!trigger.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::MayCreateObjectCombatDamagePrevention,
            ..
        }
    )));
    assert_optional_combat_damage_prevention_takes_the_may_action();

    let activated = card
        .abilities
        .iter()
        .find(|ability| ability.spec.activation.is_some())
        .expect("blocking damage activation");
    assert_eq!(
        activated.spec.targets[0].predicate,
        TargetSpecPredicate::CreatureBlockedBySource
    );
    assert!(activated.spec.activation.as_ref().unwrap().taps_source);
    assert!(
        activated
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { value: 1, .. }))
    );
    assert!(activated.program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Damage,
            ..
        }
    )));
}

pub(crate) fn assert_royal_guard_unblocked_redirection_lowers_to_runtime_replacement() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000902",
        "name": "Generic Royal Guard",
        "layout": "normal",
        "mana_cost": "{3}{W}{W}",
        "type_line": "Creature — Human Soldier",
        "oracle_text": "{T}: All combat damage that would be dealt to you by unblocked creatures this turn is dealt to this creature instead.",
        "power": "2",
        "toughness": "5",
    })
    .to_string();
    let card = crate::compile_oracle_fixture(&source, &default_ruleset().expect("ruleset"))
        .expect("unblocked redirection card");
    let ability = &card.abilities[0];
    assert!(
        ability
            .spec
            .activation
            .as_ref()
            .expect("activation")
            .taps_source
    );
    assert!(matches!(
        crate::decode_created_replacement(&ability.program),
        Some(crate::CreatedReplacement::UnblockedCombatDamageToSource)
    ));
}

pub(crate) fn assert_pit_trap_destroy_contract_keeps_attacking_flying_exclusions_and_no_regeneration()
 {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000903",
        "name": "Generic Pit Trap",
        "layout": "normal",
        "mana_cost": "{2}",
        "type_line": "Artifact",
        "oracle_text": "{2}, {T}, Sacrifice this artifact: Destroy target attacking creature without flying. It can't be regenerated.",
    })
    .to_string();
    let card = crate::compile_oracle_fixture(&source, &default_ruleset().expect("ruleset"))
        .expect("destroy trap card");
    let ability = &card.abilities[0];
    // Node lowering: an attacking creature without flying, destroyed
    // without regeneration.
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(ability),
        [
            crate::compiler_drk_capability_tests::Step::Bool(false),
            crate::compiler_drk_capability_tests::Step::Action(ActionKind::DestroyObject),
        ]
    );
    assert_eq!(
        ability.spec.targets[0].predicate,
        TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: vizier_rules::ObjectPredicate::All(vec![
                vizier_rules::ObjectPredicate::CardTypes(
                    crate::PermanentType::Creature.runtime_bit()
                ),
                vizier_rules::ObjectPredicate::Not(Box::new(
                    vizier_rules::ObjectPredicate::Keyword(GrantedKeyword::Flying.runtime_tag())
                )),
                vizier_rules::ObjectPredicate::Attacking,
            ]),
            inputs: vec![],
        }
    );
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            ..
        }
    )));
}

pub(crate) fn assert_norritt_blue_untap_and_any_turn_attack_requirement_compile_typed_windows() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000904",
        "name": "Generic Imp Controller",
        "layout": "normal",
        "mana_cost": "{3}{B}",
        "type_line": "Creature — Imp",
        "oracle_text": "{T}: Untap target blue creature.\n{T}: Choose target non-Wall creature the active player has controlled continuously since the beginning of the turn. That creature attacks this turn if able. Destroy it at the beginning of the next end step if it didn't attack this turn. Activate only before attackers are declared.",
        "power": "1",
        "toughness": "1",
    })
    .to_string();
    let card = crate::compile_oracle_fixture(&source, &default_ruleset().expect("ruleset"))
        .expect("typed attack requirement card");

    let first = &card.abilities[0];
    assert!(
        matches!(&first.spec.targets[0].predicate,
            TargetSpecPredicate::ObjectMatching {
                domain:vizier_content_magic::TargetObjectDomain::Permanent,
                predicate:ObjectPredicate::All(parts),inputs,
            } if inputs.is_empty() && parts.len()==2
                && parts.contains(&ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit()))
                && parts.contains(&ObjectPredicate::Colors(ManaColor::Blue.runtime_bit()))
        ),
        "{:?}",
        first.spec.targets
    );
    assert!(
        matches!(first.program.operations.as_slice(), [
        Operation::ValidateTarget { target,target_spec:1 },
        Operation::ConstBool { out,value:false },
        Operation::ProposeEvent { kind:vizier_rules::ProposalKind::TapState,inputs },
        Operation::Return,
    ] if inputs.as_slice()==[*target,*out]),
        "{:?}",
        first.program
    );
    let attack =
        card.abilities
            .iter()
            .find(|ability| {
                ability.spec.activation.as_ref().is_some_and(|activation| {
                    activation.timing == ActivationTiming::BeforeAttackers
                })
            })
            .expect("before-attackers attack ability");
    assert!(matches!(
        attack.spec.targets[0].predicate,
        TargetSpecPredicate::ActivePlayerContinuousCreatureWithoutSubtype(ref subtype)
            if subtype == "Wall"
    ));
    assert!(attack.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CreateRuleEffect,
            ..
        }
    )));
    assert!(attack.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            ..
        }
    )));
    assert!(attack.program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstCapturedRule {
            value: vizier_rules::CapturedRuleKind::AttackIfAble,
            ..
        }
    )));
    assert!(attack.program.operations.iter().any(|op| matches!(op, Operation::ConstScheduleBoundary { value, .. } if *value == vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End))));
}

fn source(name: &str, oracle_text: &str, type_line: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000301",
        "name": name,
        "layout": "normal",
        "mana_cost": "{2}{G}",
        "type_line": type_line,
        "oracle_text": oracle_text,
    })
    .to_string()
}

fn assert_rules_text(card: crate::CompiledCard, expected: &str) {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    vizier_content_magic::validate_catalog(&catalog, &linked).expect("valid catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).expect("rules text"), expected);
}

fn assert_delayed_draw_program(card: &crate::CompiledCard) {
    let [primary, delayed] = card.abilities.as_slice() else {
        panic!("expected spell and delayed draw")
    };
    assert!(primary.program.operations.iter().any(|op| matches!(op, Operation::ConstScheduleBoundary { value, .. } if *value == vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::Upkeep))));
    assert!(primary.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            ..
        }
    )));
    let ruleset = crate::default_ruleset().expect("ruleset");
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(card)).expect("linked rules");
    let catalog = crate::build_catalog(vec![card.clone()], &linked).expect("catalog");
    vizier_content_magic::validate_catalog(&catalog, &linked).expect("valid delayed program");
    let [controller] = delayed.program.parameters.as_slice() else {
        panic!("delayed draw controller")
    };
    assert!(
        matches!(delayed.program.operations.as_slice(), [Operation::ConstInt { out, value: 1 }, Operation::ProposeEvent { kind: vizier_rules::ProposalKind::Draw, inputs }, Operation::Return] if inputs.as_slice() == [*controller, *out])
    );
}

fn assert_ice_oracle_clauses_lower_to_shared_typed_effects() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let foxfire = crate::compile_oracle_fixture(
        &source(
            "Foxfire",
            "Untap target attacking creature. Prevent all combat damage that would be dealt to and dealt by that creature this turn.\nDraw a card at the beginning of the next turn's upkeep.",
            "Instant",
        ),
        &ruleset,
    )
    .expect("Foxfire");
    let primary = &foxfire.abilities[0];
    assert!(
        matches!(&primary.spec.targets[0].predicate, TargetSpecPredicate::ObjectMatching { predicate: ObjectPredicate::All(parts), .. } if parts.contains(&ObjectPredicate::Attacking) && parts.contains(&ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit())))
    );
    assert!(primary.program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::TapState,
            ..
        }
    )));
    assert!(primary.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CreateObjectCombatDamagePrevention,
            ..
        }
    )));
    assert_delayed_draw_program(&foxfire);
    assert_eq!(foxfire.abilities.len(), 2);

    let heal = crate::compile_oracle_fixture(
        &source(
            "Heal",
            "Prevent the next 1 damage that would be dealt to any target this turn.\nDraw a card at the beginning of the next turn's upkeep.",
            "Instant",
        ),
        &ruleset,
    )
    .expect("Heal");
    let primary = &heal.abilities[0];
    assert_eq!(primary.spec.targets[0].predicate, TargetSpecPredicate::Any);
    assert!(
        primary
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { value: 1, .. }))
    );
    assert!(primary.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CreatePreventionShield,
            ..
        }
    )));
    assert_delayed_draw_program(&heal);

    let touch = crate::compile_oracle_fixture(
        &source(
            "Touch of Death",
            "Touch of Death deals 1 damage to target player or planeswalker. You gain 1 life.\nDraw a card at the beginning of the next turn's upkeep.",
            "Sorcery",
        ),
        &ruleset,
    )
    .expect("Touch of Death");
    let primary = &touch.abilities[0];
    assert_eq!(
        primary.spec.targets[0].predicate,
        TargetSpecPredicate::PlayerOrPlaneswalker
    );
    assert!(
        primary
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { value: 1, .. }))
    );
    for kind in [
        vizier_rules::ProposalKind::Damage,
        vizier_rules::ProposalKind::LifeChange,
    ] {
        assert!(primary.program.operations.iter().any(
            |op| matches!(op, Operation::ProposeEvent { kind: actual, .. } if *actual == kind)
        ));
    }
    assert_delayed_draw_program(&touch);
    let touch_rules = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&touch))
        .expect("Touch of Death linked rules");
    let touch_catalog = crate::build_catalog(vec![touch], &touch_rules).expect("Touch catalog");
    let touch_report = crate::RulesTextRenderer::new(&touch_catalog, crate::ReminderPolicy::None)
        .render_card(touch_catalog.cards[0].id);
    assert!(touch_report.is_complete(), "{:?}", touch_report.errors);
    assert_eq!(
        touch_report
            .plain_text(&touch_catalog)
            .expect("Touch rules text"),
        "Touch of Death deals 1 damage to target player or planeswalker. You gain 1 life.\nDraw a card at the beginning of the next turn's upkeep."
    );

    let mind_ravel = crate::compile_oracle_fixture(
        &source(
            "Mind Ravel",
            "Target player discards a card.\nDraw a card at the beginning of the next turn's upkeep.",
            "Sorcery",
        ),
        &ruleset,
    )
    .expect("Mind Ravel");
    let primary = &mind_ravel.abilities[0];
    assert_eq!(
        primary.spec.targets[0].predicate,
        TargetSpecPredicate::Player
    );
    assert!(primary.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::DiscardChosen,
            ..
        } | Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Discard,
            ..
        }
    )));
    assert_delayed_draw_program(&mind_ravel);
    let mind_rules = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&mind_ravel))
        .expect("Mind Ravel linked rules");
    let mind_catalog = crate::build_catalog(vec![mind_ravel], &mind_rules).expect("Mind catalog");
    let mind_report = crate::RulesTextRenderer::new(&mind_catalog, crate::ReminderPolicy::None)
        .render_card(mind_catalog.cards[0].id);
    assert!(mind_report.is_complete(), "{:?}", mind_report.errors);
    assert_eq!(
        mind_report
            .plain_text(&mind_catalog)
            .expect("Mind Ravel rules text"),
        "Target player discards a card.\nDraw a card at the beginning of the next turn's upkeep."
    );
}

fn assert_delayed_draw_renders_with_the_next_turn_upkeep_wording() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(
        &source(
            "Delayed Draw",
            "Draw a card at the beginning of the next turn's upkeep.",
            "Sorcery",
        ),
        &ruleset,
    )
    .expect("delayed draw");
    let linked_rules =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked rules");
    let catalog = crate::build_catalog(vec![card], &linked_rules).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rules text"),
        "Draw a card at the beginning of the next turn's upkeep."
    );

    let clairvoyance = crate::compile_oracle_fixture(
        &source(
            "Clairvoyance",
            "Look at target player's hand.\nDraw a card at the beginning of the next turn's upkeep.",
            "Instant",
        ),
        &ruleset,
    )
    .expect("Clairvoyance");
    let [primary, delayed] = clairvoyance.abilities.as_slice() else {
        panic!("expected inspection and its delayed draw")
    };
    let [subject, viewer, ability] = primary.program.parameters.as_slice() else {
        panic!("expected target player, controller and scheduling ability")
    };
    assert!(
        matches!(primary.program.operations.as_slice(), [
            Operation::ValidateTarget { target, target_spec: 1 },
            Operation::ConstBool { out: random, value: false },
            Operation::ApplyAction { kind: ActionKind::InspectHand, inputs: inspect, .. },
            Operation::ConstScheduleBoundary { out: when, value: boundary },
            Operation::ApplyAction { kind: ActionKind::ScheduleProgram, inputs: schedule, .. },
            Operation::Return,
        ] if target == subject && inspect.as_slice() == [*viewer, *subject, *random]
            && *boundary == vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::Upkeep)
            && schedule.as_slice() == [*ability, *when]),
        "{:?}",
        primary.program
    );
    let [controller] = delayed.program.parameters.as_slice() else {
        panic!("expected only the controller for the delayed draw")
    };
    assert!(
        matches!(delayed.program.operations.as_slice(), [
            Operation::ConstInt { out: count, value: 1 },
            Operation::ProposeEvent { kind: vizier_rules::ProposalKind::Draw, inputs },
            Operation::Return,
        ] if inputs.as_slice() == [*controller, *count]),
        "{:?}",
        delayed.program
    );
    let linked_rules = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&clairvoyance))
        .expect("linked rules");
    let catalog = crate::build_catalog(vec![clairvoyance], &linked_rules).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rules text"),
        "Look at target player's hand.\nDraw a card at the beginning of the next turn's upkeep."
    );
}

fn assert_targeted_banding_spell_composes_with_delayed_draw() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let oracle = "Target creature gains banding until end of turn. (Any creatures with banding, and up to one without, can attack in a band. Bands are blocked as a group. If any creatures with banding a player controls are blocking or being blocked by a creature, that player divides that creature's combat damage, not its controller, among any of the creatures it's being blocked by or is blocking.)\nDraw a card at the beginning of the next turn's upkeep.";
    let rendered_oracle = "Target creature gains banding until end of turn.\nDraw a card at the beginning of the next turn's upkeep.";
    let card = crate::compile_oracle_fixture(&source("Formation", oracle, "Instant"), &ruleset)
        .expect("Formation");
    let ability = &card.abilities[0];
    assert_eq!(ability.spec.targets.len(), 1);
    assert!(
        ability
            .referenced_keywords()
            .any(|keyword| keyword == GrantedKeyword::Banding)
    );
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            ..
        }
    )));
    assert_delayed_draw_program(&card);
    let linked_rules =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked rules");
    let catalog = crate::build_catalog(vec![card], &linked_rules).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rules text"),
        rendered_oracle
    );
}

pub(crate) fn assert_ice_behavior_support() {
    assert_assigned_ice_cards_reach_typed_compiler();
    assert_ice_oracle_clauses_lower_to_shared_typed_effects();
    crate::compiler_ice_snow_tests::assert_ice_snow_landwalk_and_snow_condition_lower_to_typed_ir();
    assert_delayed_draw_renders_with_the_next_turn_upkeep_wording();
    assert_assigned_ice_cards_compile_and_render_their_oracle_text();
    assert_vertigo_compiles_damage_and_targeted_keyword_removal();
    assert_ghostly_flame_compiles_a_damage_source_color_override();
    assert_sacred_boon_compiles_a_prevention_rider_and_end_step_companion();
    assert_conditional_modal_blasts_announce_a_mode();
    assert_ice_trigger_clauses_round_trip_through_rules_text();
    spell_cast_may_pay_untap_compiles_for_colored_spells();
    combat_power_attack_restriction_compiles_and_renders();
    battle_cry_compiles_to_untap_and_delayed_block_pump();
}

/// The colored-source damage and attack-wide destruction triggers rebuild
/// their exact Oracle sentences from their typed operands.
fn assert_ice_trigger_clauses_round_trip_through_rules_text() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (name, type_line, oracle_text) in [
        (
            "Generic Damage Ward",
            "Enchantment",
            "Whenever a red creature or spell deals damage, this enchantment deals that much damage to that creature's or spell's controller.",
        ),
        (
            "Generic Attack Purge",
            "Enchantment",
            "Whenever a player attacks with one or more creatures, destroy all untapped non-Wall creatures that player controls that didn't attack, except for creatures the player hasn't controlled continuously since the beginning of the turn.",
        ),
    ] {
        let card = crate::compile_oracle_fixture(&source(name, oracle_text, type_line), &ruleset)
            .expect("ICE trigger clause");
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("trigger rules");
        let catalog = crate::build_catalog(vec![card], &linked).expect("trigger catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("trigger rules text"),
            oracle_text
        );
    }
}

fn assert_conditional_modal_blasts_announce_a_mode() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (color, name, expected) in [
        ("red", "Hydroblast", crate::ManaColor::Red),
        ("blue", "Pyroblast", crate::ManaColor::Blue),
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-0000-0000-000000000239","name":"{name}","layout":"normal","mana_cost":"{{U}}","type_line":"Instant","oracle_text":"Choose one —\n• Counter target spell if it's {color}.\n• Destroy target permanent if it's {color}."}}"#
        );
        let compiled =
            crate::compile_oracle_fixture(&source, &ruleset).expect("conditional modal blast");
        // The caster announces a mode (rule 601.2b). Each mode has its own
        // target of any color, and the color guards the resolution.
        let [counter, destroy] = compiled.abilities[0].modes.as_slice() else {
            panic!("expected two modes");
        };
        for mode in [counter, destroy] {
            assert_eq!(mode.targets.len(), 1);
            assert!(
                mode.program
                    .operations
                    .iter()
                    .any(|operation| matches!(operation, vizier_rules::Operation::If { .. }))
            );
            // A spell answers from its target. A permanent is filtered.
            let mask = expected.runtime_bit();
            assert!(
                mode.program
                    .operations
                    .iter()
                    .any(|operation| match operation {
                        vizier_rules::Operation::ConstInt { value, .. } =>
                            *value == i64::from(mask),
                        vizier_rules::Operation::SelectMatching { predicate, .. } => {
                            *predicate == vizier_rules::ObjectPredicate::Colors(mask)
                        }
                        _ => false,
                    })
            );
        }
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("blast rules");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("blast catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("blast rules text"),
            format!(
                "Choose one —\n• Counter target spell if it's {color}.\n• Destroy target permanent if it's {color}."
            )
        );
    }
}

fn spell_cast_may_pay_untap_compiles_for_colored_spells() {
    let ruleset = default_ruleset().expect("ruleset");
    for (name, color_name, color) in [
        ("Generic White Talisman", "white", ManaColor::White),
        ("Generic Black Talisman", "black", ManaColor::Black),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-0000-0000-000000000999",
            "name": name,
            "layout": "normal",
            "mana_cost": "{2}",
            "type_line": "Artifact",
            "oracle_text": format!(
                "Whenever a player casts a {color_name} spell, you may pay {{3}}. If you do, untap target permanent."
            ),
        })
        .to_string();
        let card = crate::compile_oracle_fixture(&source, &ruleset).expect(name);
        let [ability] = card.abilities.as_slice() else {
            panic!("spell-cast trigger")
        };
        let trigger = ability.spec.trigger.as_ref().expect("trigger spec");
        assert_eq!(trigger.event, TriggerEventKind::SpellCast);
        assert_eq!(trigger.controller_scope, crate::TriggerControllerScope::Any);
        assert_eq!(
            trigger.object_filter,
            Some(TargetSpecPredicate::spell_color(color))
        );
        assert!(matches!(
            ability.spec.targets.as_slice(),
            [crate::TargetSpec {
                count_binding: crate::TargetCountBinding::Fixed,
                minimum: 1,
                maximum: 1,
                predicate: TargetSpecPredicate::Permanent,
                ..
            }]
        ));
        assert!(
            matches!(&ability.spec.resolution_payment.as_ref().unwrap().cost, crate::ResolutionPaymentCostSpec::Fixed(cost) if cost.symbols == [crate::ManaSymbol::Generic(3)])
        );
        assert!(
            ability
                .program
                .operations
                .iter()
                .any(|op| matches!(op, Operation::ConstBool { value: false, .. }))
        );
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                ..
            }
        )));
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked rules");
        let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rules text"),
            format!(
                "Whenever a player casts a {color_name} spell, you may pay {{3}}. If you do, untap target permanent."
            )
        );
    }
}

fn combat_power_attack_restriction_compiles_and_renders() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-0000-0000-000000000998",
        "name": "Generic Power Restricted Mutant",
        "layout": "normal",
        "mana_cost": "{2}{R}{R}",
        "type_line": "Creature — Goblin Mutant",
        "oracle_text": "Trample\nThis creature can't attack if defending player controls an untapped creature with power 3 or greater.\nThis creature can't block creatures with power 3 or greater.",
        "power": "5",
        "toughness": "3",
        "keywords": ["Trample"],
    })
    .to_string();
    let card = crate::compile_oracle_fixture(&source, &ruleset).expect("power-restricted mutant");
    let attack = card.abilities.iter().find(|ability| ability.program.operations.iter().any(|op| matches!(op, Operation::EmitRestriction { kind: vizier_rules::RestrictionKind::CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast, .. }))).expect("attack restriction");
    assert!(
        card.abilities.iter().any(
            |ability| ability.program.operations.iter().any(|op| matches!(
                op,
                Operation::EmitRestriction {
                    kind: vizier_rules::RestrictionKind::CantBlockAttackerPowerAtLeast,
                    ..
                }
            ))
        )
    );
    assert!(
        attack
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { value: 3, .. }))
    );
    assert!(attack.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::EmitRestriction {
            kind: vizier_rules::RestrictionKind::CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast,
            ..
        }
    )));
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked rules");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rules text"),
        "Trample\nThis creature can't attack if defending player controls an untapped creature with power 3 or greater.\nThis creature can't block creatures with power 3 or greater."
    );
}

fn battle_cry_compiles_to_untap_and_delayed_block_pump() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-0000-0000-000000000997",
        "name": "Generic Battle Cry",
        "layout": "normal",
        "mana_cost": "{2}{W}",
        "type_line": "Instant",
        "oracle_text": "Untap all white creatures you control.\nWhenever a creature blocks this turn, it gets +0/+1 until end of turn."
    })
    .to_string();
    let card = crate::compile_oracle_fixture(&source, &ruleset).expect("Battle Cry");
    let delayed = card
        .abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Spell)
        .expect("composed spell ability");
    assert!(delayed.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            ..
        }
    )));
    assert!(delayed.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ConstDuration {
            value: vizier_rules::DurationKind::UntilEndOfTurn,
            ..
        }
    )));
    assert!(!delayed.continuous_programs.is_empty());
    assert_eq!(
        card.abilities
            .iter()
            .filter(|ability| ability.spec.kind == crate::AbilityKind::Spell)
            .count(),
        1,
        "both Oracle clauses resolve through one spell ability"
    );
    assert!(card.abilities.iter().any(|ability| {
        ability
            .link
            .is_some_and(|link| link.role == crate::AbilityLinkRole::Pair)
            && ability
                .spec
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.event == TriggerEventKind::BecomesBlocking)
            && ability.continuous_programs.is_empty()
    }));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
        .expect("Battle Cry linked rules");
    let catalog = crate::build_catalog(vec![card], &linked).expect("Battle Cry catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("Battle Cry rules text"),
        "Untap all white creatures you control.\nWhenever a creature blocks this turn, it gets +0/+1 until end of turn."
    );
    trailblazer_compiles_as_a_targeted_temporary_blocking_prohibition();
    johtull_wurm_compiles_as_a_signed_blocked_count_pump();
    essence_flare_compiles_its_attached_pump_and_minus_zero_minus_one_trigger();
    stone_spirit_compiles_flying_as_a_typed_blocker_restriction();
}

fn trailblazer_compiles_as_a_targeted_temporary_blocking_prohibition() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(
        &source(
            "Generic Trailblazer",
            "Target creature can't be blocked this turn.",
            "Instant",
        ),
        &ruleset,
    )
    .expect("target creature cannot be blocked");
    let ability = &card.abilities[0];
    assert_eq!(ability.spec.targets.len(), 1);
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstDuration {
            value: vizier_rules::DurationKind::UntilEndOfTurn,
            ..
        }
    )));
    assert!(
        ability
            .continuous_programs
            .iter()
            .any(|program| program.operations.iter().any(|op| matches!(
                op,
                Operation::EmitContribution {
                    kind: vizier_rules::ContributionKind::CantBeBlocked,
                    ..
                }
            )))
    );
    assert_rules_text(card, "Target creature can't be blocked this turn.");
}

fn johtull_wurm_compiles_as_a_signed_blocked_count_pump() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(
        &source(
            "Generic Wurm",
            "Whenever this creature becomes blocked, it gets -2/-1 until end of turn for each creature blocking it beyond the first.",
            "Creature — Wurm",
        ),
        &ruleset,
    )
    .expect("blocked-count trigger");
    let [ability] = card.abilities.as_slice() else {
        panic!("one blocked-count ability");
    };
    assert_eq!(
        ability.spec.trigger.as_ref().expect("trigger").event,
        TriggerEventKind::BecomesBlocked
    );
    let operations = &ability.program.operations;
    for scale in [-2, -1] {
        assert!(
            operations
                .iter()
                .any(|op| matches!(op,Operation::ConstInt{value,..} if *value==scale))
        );
    }
    assert!(operations.iter().any(|op| matches!(
        op,
        Operation::ConstDuration {
            value: vizier_rules::DurationKind::UntilEndOfTurn,
            ..
        }
    )));
    assert_rules_text(
        card,
        "Whenever this creature becomes blocked, it gets -2/-1 until end of turn for each creature blocking it beyond the first.",
    );
}

fn essence_flare_compiles_its_attached_pump_and_minus_zero_minus_one_trigger() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let input = source(
        "Generic Essence Flare",
        "Enchant creature\nEnchanted creature gets +2/+0.\nAt the beginning of the upkeep of enchanted creature's controller, put a -0/-1 counter on that creature.",
        "Enchantment — Aura",
    );
    let compiled = crate::compile_oracle_fixture(&input, &ruleset).expect("Essence Flare");
    let counter = compiled.abilities.last().unwrap();
    assert_eq!(
        counter.trigger_captures.as_deref(),
        Some([crate::TriggerCapture::StepAttachedObject].as_slice())
    );
    assert!(counter.program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::CounterChange,
            ..
        }
    )));
    assert!(
        compiled.abilities[1]
            .static_selector
            .as_ref()
            .is_some_and(crate::StaticPermanentSelector::attached_to_source)
    );
    assert!(
        matches!(compiled.abilities[1].program.operations.as_slice(), [
        Operation::ConstInt { out: power, value: 2 },
        Operation::ConstInt { out: toughness, value: 0 },
        Operation::EmitContribution { kind: vizier_rules::ContributionKind::ModifyPowerToughness, inputs },
        Operation::Return,
    ] if inputs.as_slice() == [*power, *toughness])
    );
    assert_rules_text(
        compiled,
        "Enchant creature\nEnchanted creature gets +2/+0.\nAt the beginning of the upkeep of enchanted creature's controller, put a -0/-1 counter on that creature.",
    );
}

fn stone_spirit_compiles_flying_as_a_typed_blocker_restriction() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(
        &source(
            "Generic Stone Spirit",
            "This creature can't be blocked by creatures with flying.",
            "Creature — Spirit",
        ),
        &ruleset,
    )
    .expect("Stone Spirit");
    let ability = &card.abilities[0];
    assert!(ability.program.operations.iter().any(|op| matches!(op, Operation::ConstInt { value, .. } if *value == GrantedKeyword::Flying.runtime_tag())));
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::EmitRestriction {
            kind: vizier_rules::RestrictionKind::CantBeBlockedByKeyword,
            ..
        }
    )));
    assert_rules_text(
        card,
        "This creature can't be blocked by creatures with flying.",
    );

    let reach = crate::compile_oracle_fixture(
        &source(
            "Generic Reach Evasion",
            "This creature can't be blocked by creatures with reach.",
            "Creature — Spirit",
        ),
        &ruleset,
    )
    .expect("generic blocker keyword restriction");
    assert!(reach.abilities[0].program.operations.iter().any(|op| matches!(op, Operation::ConstInt { value, .. } if *value == GrantedKeyword::Reach.runtime_tag())));
    assert!(
        reach.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::EmitRestriction {
                    kind: vizier_rules::RestrictionKind::CantBeBlockedByKeyword,
                    ..
                }
            ))
    );
}

#[test]
fn delayed_draw_composition_preserves_numeric_damage_and_payment() {
    crate::compiler_delayed_draw_tests::assigned_ice_spells_share_capture_free_delayed_draw_lowering();
    assert_targeted_banding_spell_composes_with_delayed_draw();
    crate::compiler_ice_delayed_draw_tests::assert_infuse_compiles_typed_target_untap_and_delayed_draw();
    crate::compiler_ice_delayed_draw_tests::assert_ray_of_erasure_compiles_mill_and_delayed_draw();
    let ruleset = crate::default_ruleset().unwrap();
    let oracle = "Generic Flare deals 1 damage to any target.\nDraw a card at the beginning of the next turn's upkeep.";
    let card = crate::compile_oracle_fixture(&source("Generic Flare", oracle, "Instant"), &ruleset)
        .unwrap();
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { value: 1, .. }))
    );
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::Damage,
                    ..
                }
            ))
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), oracle);
    let payment = source(
        "Generic Delayed Counter",
        "Counter target spell unless its controller pays {1}.\nDraw a card at the beginning of the next turn's upkeep.",
        "Instant",
    );
    assert!(crate::compile_oracle_fixture(&payment, &ruleset).is_ok());

    scarabs::ice_scarabs_compile_color_blocking_and_opponent_conditions();
    scarabs::spectral_shield_composes_characteristics_and_spell_targeting();
}

#[path = "compiler_ice_tests/scarabs.rs"]
mod scarabs;

#[path = "compiler_ice_sacrifice_tests.rs"]
mod sacrifice;
pub(crate) use sacrifice::{
    freyalise_supplicant_compiler_assertions, gangrenous_zombies_compiler_assertions,
    goblin_lyre_compiler_assertions, hecatomb_compiler_assertions, sunstone_compiler_assertions,
    time_bomb_compiler_assertions,
};

#[path = "compiler_ice_choice_tests.rs"]
mod choices;
pub(crate) use choices::{
    ice_chromatic_armor_reaches_typed_counter_and_color_compiler,
    ice_elvish_healer_reaches_typed_conditional_prevention_compiler,
    ice_vexing_arcanix_reaches_typed_card_name_compiler,
};

pub(super) fn bone_shaman_activation_compiles_as_a_typed_rule_effect() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000902","name":"Bone Shaman","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Human Shaman","oracle_text":"{B}: Until end of turn, this creature gains \"Creatures dealt damage by this creature this turn can't be regenerated this turn.\"","power":"1","toughness":"1"}"#;
    let bone = crate::compile_oracle_fixture(source, &ruleset).unwrap();
    assert!(
        bone.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ConstCapturedRule {
                    value: vizier_rules::CapturedRuleKind::CantRegenerateDamagedBySource,
                    ..
                }
            ))
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&bone)).unwrap();
    let catalog = crate::build_catalog(vec![bone.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert!(
        bone.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CreateRuleEffect,
                    ..
                }
            ))
    );
}

#[test]
pub(super) fn fylgja_activations_compile_with_healing_counters() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000901","name":"Fylgja","layout":"normal","mana_cost":"{2}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nThis Aura enters with four healing counters on it.\nRemove a healing counter from this Aura: Prevent the next 1 damage that would be dealt to enchanted creature this turn.\n{2}{W}: Put a healing counter on this Aura."}"#;
    let rules = default_ruleset().unwrap();
    let compiled = crate::compile_oracle_fixture(source, &rules).unwrap();
    assert!(compiled.abilities.iter().any(|ability| matches!(
        ability.program.operations.as_slice(),
        [Operation::ConstInt { out: kind, value },
         Operation::ConstInt { out: count, value: 4 },
         Operation::ApplyAction { kind: ActionKind::PutEntryCounters, inputs, .. },
         Operation::Return]
        if *value == CounterKind::Healing.runtime_tag()
            && inputs.get(1..).is_some_and(|rest| rest == [*kind, *count])
    )));
    let shield = compiled
        .abilities
        .iter()
        .find(|ability| {
            ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::CreatePreventionShield,
                        ..
                    }
                )
            })
        })
        .unwrap();
    assert!(shield.program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: vizier_rules::QueryKind::AttachedObject,
            ..
        }
    )));
    let cost = crate::SourceCounterCostSpec {
        counter: CounterKind::Healing,
        count: 1,
    };
    assert_eq!(
        shield.spec.activation.as_ref().unwrap().source_counter_cost,
        Some(cost)
    );
    assert!(
        compiled
            .abilities
            .iter()
            .any(
                |ability| ability.program.operations.iter().any(|op| matches!(
                    op,
                    Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::CounterChange,
                        ..
                    }
                ))
            )
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

pub(super) fn karplusan_yeti_activation_compiles_as_power_exchange() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000903","name":"Karplusan Yeti","layout":"normal","mana_cost":"{3}{R}","type_line":"Creature — Yeti","oracle_text":"{T}: This creature deals damage equal to its power to target creature. That creature deals damage equal to its power to this creature.","power":"3","toughness":"3"}"#;
    let yeti = crate::compile_oracle_fixture(source, &ruleset).expect("Karplusan Yeti");
    assert!(
        yeti.abilities[0]
            .spec
            .activation
            .as_ref()
            .unwrap()
            .taps_source
    );
    assert_eq!(yeti.abilities[0].spec.targets.len(), 1);
    let operations = &yeti.abilities[0].program.operations;
    let source_power = operations
        .iter()
        .find_map(|op| match op {
            Operation::Query {
                out,
                kind: QueryKind::ObjectPower,
                ..
            } => Some(*out),
            _ => None,
        })
        .expect("source power");
    let target_power = operations
        .iter()
        .find_map(|op| match op {
            Operation::Query {
                out,
                kind: QueryKind::TargetPower,
                ..
            } => Some(*out),
            _ => None,
        })
        .expect("target power");
    let amounts: Vec<_> = operations
        .iter()
        .filter_map(|op| match op {
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Damage,
                inputs,
            } => inputs.get(1).copied(),
            _ => None,
        })
        .collect();
    assert_eq!(amounts.len(), 2);
    for (power, amount) in [source_power, target_power].into_iter().zip(amounts) {
        let clamp = operations
            .iter()
            .position(|op| {
                matches!(op, Operation::CheckedSubtractFloorZero {
                out, left, ..
            } if *out == amount && *left == power)
            })
            .expect("damage amount clamps its power");
        let Operation::CheckedSubtractFloorZero { right: zero, .. } = &operations[clamp] else {
            unreachable!()
        };
        assert!(operations[..clamp].iter().any(|op| matches!(
            op,
            Operation::Query { out, kind: QueryKind::ObjectPower | QueryKind::TargetPower, .. }
                if *out == power
        )));
        assert!(operations[..clamp].iter().any(|op| matches!(
            op,
            Operation::ConstInt { out, value: 0 } if out == zero
        )));
        assert!(operations[clamp + 1..].iter().any(|op| matches!(
            op,
            Operation::ProposeEvent { kind: vizier_rules::ProposalKind::Damage, inputs }
                if inputs.get(1) == Some(&amount)
        )));
    }
    assert_eq!(
        yeti.abilities[0]
            .program
            .operations
            .iter()
            .filter(|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        kind: QueryKind::ObjectPower | QueryKind::TargetPower,
                        ..
                    }
                )
            })
            .count(),
        2
    );
}

pub(super) fn adarkar_wastes_activation_compiles_with_controller_damage() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000904","name":"Adarkar Wastes","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}: Add {C}.\n{T}: Add {W} or {U}. This land deals 1 damage to you."}"#;
    let node = crate::compile_oracle_fixture(source, &ruleset).expect("Adarkar Wastes");
    assert_eq!(node.abilities.len(), 2);
    assert!(node.abilities.iter().all(|ability| {
        ability
            .spec
            .activation
            .as_ref()
            .is_some_and(|activation| activation.taps_source && activation.mana_ability)
    }));
    assert_eq!(
        node.abilities[1]
            .spec
            .activation
            .as_ref()
            .unwrap()
            .mana_kind_choices,
        [ManaColor::White, ManaColor::Blue]
    );
    let damage = &node.abilities[1].program.operations;
    assert!(
        damage
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { value: 1, .. }))
    );
    assert!(damage.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Damage,
            ..
        }
    )));
    assert_rules_text(
        node,
        "{T}: Add {C}.\n{T}: Add {W} or {U}. This land deals 1 damage to you.",
    );
}

/// The Oracle "you may have it assign no combat damage this turn" reaches the
/// optional action, which is what asks its controller; the mandatory
/// prevention above keeps the plain action and resolves without a choice.
fn assert_optional_combat_damage_prevention_takes_the_may_action() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000902",
        "name": "Generic Optional Cloak",
        "layout": "normal",
        "mana_cost": "{1}{B}",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant creature you control\nWhenever enchanted creature attacks and isn't blocked, you may have it assign no combat damage this turn. If you do, defending player discards a card at random.",
        "keywords": ["Enchant"],
    })
    .to_string();
    let card = crate::compile_oracle_fixture(&source, &default_ruleset().expect("ruleset"))
        .expect("optional prevention card");
    let trigger = card
        .abilities
        .iter()
        .find(|ability| ability.spec.trigger.is_some())
        .unwrap();
    assert_eq!(
        trigger.spec.trigger.as_ref().unwrap().event,
        TriggerEventKind::AttackerUnblocked
    );
    assert!(trigger.display.is_some());
    assert!(trigger.program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstCapturedRule {
            value: vizier_rules::CapturedRuleKind::AssignsNoCombatDamage,
            ..
        }
    )));
    assert!(trigger.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::CreateRuleEffect,
            ..
        }
    )));
    assert!(!trigger.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::CreateObjectCombatDamagePrevention,
            ..
        }
    )));
}

fn assert_assigned_ice_cards_compile_and_render_their_oracle_text() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (name, mana_cost, type_line, oracle_text) in [
        (
            "Lava Burst",
            "{X}{R}",
            "Sorcery",
            "Lava Burst deals X damage to any target. If Lava Burst would deal damage to a creature, that damage can't be prevented or dealt instead to another permanent or player.",
        ),
        (
            "Seizures",
            "{1}{B}",
            "Enchantment — Aura",
            "Enchant creature\nWhenever enchanted creature becomes tapped, this Aura deals 3 damage to that creature's controller unless that player pays {3}.",
        ),
        (
            "Lim-Dûl's Hex",
            "{1}{B}",
            "Enchantment",
            "At the beginning of your upkeep, for each player, this enchantment deals 1 damage to that player unless they pay {B} or {3}.",
        ),
        (
            "Soul Barrier",
            "{2}{U}",
            "Enchantment",
            "Whenever an opponent casts a creature spell, this enchantment deals 2 damage to that player unless they pay {2}.",
        ),
    ] {
        let card = crate::compile_oracle_fixture(
            &serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000302",
                "name": name,
                "layout": "normal",
                "mana_cost": mana_cost,
                "type_line": type_line,
                "oracle_text": oracle_text,
                "keywords": if name == "Seizures" { vec!["Enchant"] } else { Vec::new() },
            })
            .to_string(),
            &ruleset,
        )
        .unwrap_or_else(|coverage| panic!("{name} coverage: {coverage:?}"));
        let linked_rules = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
            .unwrap_or_else(|error| panic!("{name} linked rules: {error}"));
        let catalog = crate::build_catalog(vec![card], &linked_rules)
            .unwrap_or_else(|error| panic!("{name} catalog: {error}"));
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{name}: {:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), oracle_text);
    }
}

fn assert_vertigo_compiles_damage_and_targeted_keyword_removal() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let input = source(
        "Vertigo",
        "Vertigo deals 2 damage to target creature with flying. That creature loses flying until end of turn.",
        "Instant",
    );
    let card = crate::compile_oracle_fixture(&input, &ruleset).expect("Vertigo");
    let ability = &card.abilities[0];
    assert!(
        matches!(&ability.spec.targets[0].predicate, TargetSpecPredicate::ObjectMatching { predicate: ObjectPredicate::All(parts), .. } if parts.contains(&ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit())) && parts.contains(&ObjectPredicate::Keyword(GrantedKeyword::Flying.runtime_tag())))
    );
    assert!(
        ability
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { value: 2, .. }))
    );
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Damage,
            ..
        }
    )));
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("Vertigo rules");
    let catalog = crate::build_catalog(vec![card], &linked).expect("Vertigo catalog");
    let ability = catalog
        .abilities
        .iter()
        .find(|ability| ability.kind == crate::AbilityKind::Spell)
        .expect("Vertigo spell ability");
    let resolution = ability.programs.resolution.expect("Vertigo resolution");
    let program = catalog.program(resolution).expect("Vertigo program");
    assert!(program.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateContinuousEffect,
                ..
            }
        )
    }));
    let contribution = catalog
        .abilities
        .iter()
        .find(|ability| ability.kind == crate::AbilityKind::Spell)
        .and_then(|ability| ability.programs.continuous.first())
        .and_then(|program| catalog.program(*program))
        .expect("Vertigo removal contribution");
    assert!(contribution.operations.iter().any(|op| matches!(
        op,
        Operation::EmitContribution {
            kind: vizier_rules::ContributionKind::RemoveKeyword,
            ..
        }
    )));
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("Vertigo rules text"),
        "Vertigo deals 2 damage to target creature with flying. That creature loses flying until end of turn."
    );
}

fn assert_ghostly_flame_compiles_a_damage_source_color_override() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(
        &source(
            "Ghostly Flame",
            "Black and/or red permanents and spells are colorless sources of damage.",
            "Enchantment",
        ),
        &ruleset,
    )
    .expect("Ghostly Flame");
    assert!(matches!(card.abilities[0].program.operations.as_slice(), [
        Operation::ConstInt { out, value },
        Operation::EmitRestriction { kind: vizier_rules::RestrictionKind::DamageSourceColorOverride, inputs },
        Operation::Return,
    ] if *value == i64::from(ManaColor::Black.runtime_bit() | ManaColor::Red.runtime_bit())
        && inputs.as_slice() == [*out]));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
        .expect("Ghostly Flame rules");
    let catalog = crate::build_catalog(vec![card], &linked).expect("Ghostly Flame catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report
            .plain_text(&catalog)
            .expect("Ghostly Flame rules text"),
        "Black and/or red permanents and spells are colorless sources of damage."
    );
}

include!("compiler_ice_prevention_tests.rs");
