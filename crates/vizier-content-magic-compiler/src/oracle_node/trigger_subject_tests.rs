use super::*;
use crate::TargetSpecOwnerRelation;
use ir::ObjectFilter as Filter;
use oracle_ir_grammar::model::mtg_types::SubType;
use vizier_content_magic::{
    DamageDealer, DamageKindFilter, DamageWatch, DamageWatchGrouping, DamagedPlayers,
};
use vizier_rules::ObjectPredicate;

#[test]
fn source_created_token_departure_preserves_subject_and_zone() {
    let value = serde_json::json!({"Object":{"event":"LeavesBattlefield","objects":{
        "kind":"AllOf","args":[{"kind":"CreatedWith","args":{"kind":"Source"}},{"kind":"Token"}]
    }}});
    let event: ir::EventSpec = serde_json::from_value(value.clone()).unwrap();
    let trigger = lower_event(&mut Lowering::default(), &event).unwrap();
    assert_eq!(trigger.spec.subject, TriggerSubject::TokenCreatedBySource);
    assert_eq!(trigger.spec.from_zone, Some(AbilityZone::Battlefield));
    assert_eq!(trigger.spec.to_zone, None);
    let mut changed = value;
    *changed
        .pointer_mut("/Object/objects/args/0/args/kind")
        .unwrap() = serde_json::json!("EventSubject");
    let event: ir::EventSpec = serde_json::from_value(changed).unwrap();
    assert!(lower_event(&mut Lowering::default(), &event).is_err());
}

#[test]
fn source_departure_selects_tokens_from_the_departed_incarnation() {
    use vizier_rules::{CaptureKind, Operation, SelectorKind};
    let value = serde_json::json!({"kind":"Triggered","args":{
        "announcement":{"modes":null,"targets":[]},
        "body":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_295_u32,
            "operation":{"kind":"Move","args":{
                "destination":{"Exile":{"arrival":{"counters":[],"states":[]},"visibility":"FaceUp"}},
                "objects":{"kind":"Zone","args":{"kind":"Permanent","scope":{"Shared":"Battlefield"},
                    "filter":{"kind":"AllOf","args":[{"kind":"CreatedWith","args":{"kind":"Source"}},{"kind":"Token"}]} }},
                "qualifiers":[]}}}}]},
        "event":{"Object":{"event":"LeavesBattlefield","objects":{"kind":"SameObject","args":{"kind":"Source"}}}},
        "intervening_if":null,"limits":{"per_turn":null,"total":null}
    }});
    let ability: ir::Ability = serde_json::from_value(value.clone()).unwrap();
    let node = super::super::frame::lower_ability(&mut Lowering::default(), &ability).unwrap();
    let super::super::NodeAbility::Triggered(triggered) = node else {
        panic!("trigger")
    };
    assert_eq!(triggered.trigger.spec.subject, TriggerSubject::Source);
    let program = &triggered.body.program;
    assert!(
        program
            .captures
            .iter()
            .any(|capture| capture.kind == CaptureKind::SourceAtCreation)
    );
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::Select { selector: SelectorKind::ObjectsInSetCreatedByObject, inputs, .. }
        if inputs.len() == 2 && program.parameters.contains(&inputs[1]))));
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::Simultaneous { .. }))
    );
    let mut invalid = value;
    *invalid
        .pointer_mut(
            "/args/body/instructions/0/args/operation/args/objects/args/filter/args/0/args/kind",
        )
        .unwrap() = serde_json::json!("EventSubject");
    let ability: ir::Ability = serde_json::from_value(invalid).unwrap();
    assert!(super::super::frame::lower_ability(&mut Lowering::default(), &ability).is_err());
}

#[test]
fn dance_of_many_normal_compilation_preserves_linked_token_operands() {
    use vizier_rules::{ActionKind, Operation, ProposalKind, SelectorKind};
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"72e1a239-11a7-4dbe-b093-65d395e3ccc9","name":"Dance of Many","layout":"normal","mana_cost":"{U}{U}","type_line":"Enchantment","oracle_text":"When this enchantment enters, create a token that's a copy of target nontoken creature.\nWhen this enchantment leaves the battlefield, exile the token.\nWhen the token leaves the battlefield, sacrifice this enchantment.\nAt the beginning of your upkeep, sacrifice this enchantment unless you pay {U}{U}."}"#).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 4);
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateTokenCopy,
                    ..
                }
            ))
    );
    assert!(
        card.abilities[1]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::Select {
                    selector: SelectorKind::ObjectsInSetCreatedByObject,
                    ..
                }
            ))
    );
    assert_eq!(
        card.abilities[2].spec.trigger.as_ref().unwrap().subject,
        TriggerSubject::TokenCreatedBySource
    );
    assert!(
        card.abilities[2]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::SacrificeObject,
                    ..
                }
            ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn source_entry_from_graveyard_preserves_origin() {
    let event: ir::EventSpec = serde_json::from_value(serde_json::json!({"ZoneChange":{
        "from":"Graveyard", "to":"Battlefield", "objects":{"kind":"AllOf","args":[
            {"kind":"OwnedBy","args":{"kind":"All"}},
            {"kind":"SameObject","args":{"kind":"Source"}}
        ]}
    }}))
    .unwrap();
    let mut lowering = Lowering::default();
    let trigger = lower_event(&mut lowering, &event).unwrap();
    assert_eq!(trigger.spec.subject, TriggerSubject::Source);
    assert_eq!(trigger.spec.from_zone, Some(AbilityZone::Graveyard));
    assert_eq!(trigger.spec.to_zone, Some(AbilityZone::Battlefield));
    let other: ir::EventSpec = serde_json::from_value(serde_json::json!({"ZoneChange":{
        "from":"Hand", "to":"Battlefield", "objects":{"kind":"SameObject","args":{"kind":"Source"}}
    }}))
    .unwrap();
    assert!(lower_event(&mut lowering, &other).is_err());
}

#[test]
fn source_entry_from_controllers_graveyard_checks_owner_and_origin() {
    let value = serde_json::json!({"ZoneChange":{
        "from":"Graveyard", "to":"Battlefield", "objects":{"kind":"AllOf","args":[
            {"kind":"OwnedBy","args":{"kind":"One","args":{"kind":"AbilityController"}}},
            {"kind":"SameObject","args":{"kind":"Source"}}
        ]}
    }});
    let event: ir::EventSpec = serde_json::from_value(value.clone()).unwrap();
    let trigger = lower_event(&mut Lowering::default(), &event).unwrap();
    assert_eq!(trigger.spec.subject, TriggerSubject::Source);
    assert_eq!(
        trigger.spec.observation_condition,
        Some(TriggerObservationCondition::FromSourceControllersZone)
    );
    // The graveyard is not the only origin. The general entry observer keeps
    // the zone and tests the owner and the identity of the entrant.
    let mut from_hand = value.clone();
    *from_hand.pointer_mut("/ZoneChange/from").unwrap() = serde_json::json!("Hand");
    let event: ir::EventSpec = serde_json::from_value(from_hand).unwrap();
    let trigger = lower_event(&mut Lowering::default(), &event).unwrap();
    assert_eq!(
        (
            trigger.spec.subject,
            trigger.spec.from_zone,
            trigger.spec.to_zone,
            trigger.spec.observation_condition,
            trigger.spec.controller_scope,
            trigger.spec.exclude_source,
        ),
        (
            TriggerSubject::Any,
            Some(AbilityZone::Hand),
            Some(AbilityZone::Battlefield),
            None,
            TriggerControllerScope::Any,
            false,
        )
    );
    assert_eq!(
        trigger.spec.object_filter,
        Some(crate::TargetSpecPredicate::ObjectMatching {
            domain: crate::TargetObjectDomain::Permanent,
            predicate: vizier_rules::ObjectPredicate::All(vec![
                vizier_rules::ObjectPredicate::OwnedBy(0),
                vizier_rules::ObjectPredicate::SameObject(1),
            ]),
            inputs: vec![
                crate::TargetSpecPredicateInput::Controller,
                crate::TargetSpecPredicateInput::Source,
            ],
        })
    );
    for (pointer, replacement) in [
        ("/ZoneChange/from", serde_json::json!("Stack")),
        (
            "/ZoneChange/objects/args/0/args/args",
            serde_json::json!({"kind":"Active"}),
        ),
        (
            "/ZoneChange/objects/args/1/args",
            serde_json::json!({"kind":"EventSubject"}),
        ),
    ] {
        let mut changed = value.clone();
        *changed.pointer_mut(pointer).unwrap() = replacement;
        let event: ir::EventSpec = serde_json::from_value(changed).unwrap();
        assert!(
            lower_event(&mut Lowering::default(), &event).is_err(),
            "accepted {pointer}"
        );
    }
}

#[test]
fn chosen_turn_requires_an_opponent_entry_binding() {
    let players = ir::PlayerSet::One(ir::PlayerRef::Chosen);
    let mut lowering = Lowering::default();
    assert!(turn(&mut lowering, &ir::TurnPoint::UpkeepBegins, &players).is_err());
    lowering.entry_value = Some(super::super::replacement::EntryChoice::Single(
        crate::EntryValueKind::Color,
    ));
    assert!(turn(&mut lowering, &ir::TurnPoint::UpkeepBegins, &players).is_err());
    lowering.entry_value = Some(super::super::replacement::EntryChoice::Single(
        crate::EntryValueKind::Opponent,
    ));
    let trigger = turn(&mut lowering, &ir::TurnPoint::UpkeepBegins, &players).unwrap();
    assert_eq!(
        trigger.spec.controller_scope,
        TriggerControllerScope::ChosenPlayer
    );
    assert_eq!(trigger.spec.step, Some(TriggerStep::Upkeep));
    lowering.zones = Some(vec![crate::AbilityZone::Graveyard]);
    assert!(turn(&mut lowering, &ir::TurnPoint::UpkeepBegins, &players).is_err());
    lowering.zones = None;
    assert!(turn(&mut lowering, &ir::TurnPoint::ExtraTurnBegins, &players).is_err());
}

#[test]
fn attached_controller_turn_requires_a_host() {
    let players = ir::PlayerSet::One(ir::PlayerRef::ControllerOf(Box::new(
        ir::ObjectRef::AttachedTo(Box::new(ir::ObjectRef::Source)),
    )));
    let mut lowering = Lowering::default();
    assert!(turn(&mut lowering, &ir::TurnPoint::UpkeepBegins, &players).is_err());
    lowering.host = Some(Host::Typed(PermanentType::Creature));
    for point in [ir::TurnPoint::UpkeepBegins, ir::TurnPoint::DrawStepBegins] {
        let trigger = turn(&mut lowering, &point, &players).unwrap();
        assert_eq!(trigger.spec.subject, TriggerSubject::AttachedObject);
        assert_eq!(trigger.spec.controller_scope, TriggerControllerScope::Any);
    }
}

#[test]
fn chosen_upkeep_damage_binds_one_event_player_for_hand_and_recipient() {
    use super::super::CompilePath;
    use vizier_rules::{Operation, ProposalKind, QueryKind};
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (amount, reverse) in [
        ("the number of cards in their hand minus 4", false),
        ("3 minus the number of cards in their hand", true),
    ] {
        let text = format!(
            "As this artifact enters, choose an opponent.\nAt the beginning of the chosen player's upkeep, this artifact deals X damage to that player, where X is {amount}."
        );
        let source = super::super::tests::probe_source("Artifact", &text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[1];
        assert_eq!(
            ability.spec.trigger.as_ref().unwrap().controller_scope,
            TriggerControllerScope::ChosenPlayer
        );
        let [player] = ability.program.parameters.as_slice() else {
            panic!("{:?}", ability.program)
        };
        let mut hand = None;
        let mut constant = None;
        let mut difference = None;
        let mut damage = false;
        for operation in &ability.program.operations {
            if let Operation::Query {
                out,
                kind: QueryKind::PlayerHandSize,
                inputs,
            } = operation
            {
                assert_eq!(inputs, &[*player]);
                hand = Some(*out);
            }
            if let Operation::ConstInt { out, value } = operation {
                assert_eq!(*value, if reverse { 3 } else { 4 });
                constant = Some(*out);
            }
            if let Operation::CheckedSubtractFloorZero { out, left, right } = operation {
                assert_eq!(
                    (Some(*left), Some(*right)),
                    if reverse {
                        (constant, hand)
                    } else {
                        (hand, constant)
                    }
                );
                difference = Some(*out);
            }
            if let Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs,
            } = operation
            {
                assert_eq!(inputs, &[*player, difference.unwrap()]);
                damage = true;
            }
        }
        assert!(difference.is_some());
        assert!(damage);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn other_player_step_binds_event_subject_and_keeps_opponents_distinct() {
    use super::super::CompilePath;
    use vizier_rules::{Operation, ProposalKind, ValueType};

    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = super::super::tests::probe_source(
        "Enchantment",
        "At the beginning of each other player's draw step, that player draws an additional card.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, TriggerEventKind::StepOrPhase);
    assert_eq!(trigger.subject, TriggerSubject::OtherPlayerStep);
    assert_eq!(trigger.controller_scope, TriggerControllerScope::Any);
    assert_eq!(trigger.step, Some(TriggerStep::Draw));
    let program = &ability.program;
    let [player] = program.parameters.as_slice() else {
        panic!("{program:?}")
    };
    assert_eq!(player.value_type, ValueType::Player);
    assert!(vizier_content_magic::trigger_controller_parameter(program).is_none());
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ProposeEvent { kind: ProposalKind::Draw, inputs } if inputs.first() == Some(player))));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();

    let mut lowering = Lowering::default();
    let step = ir::TurnPoint::DrawStepBegins;
    let opponents = ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController);
    let other = turn(&mut lowering, &step, &opponents).unwrap();
    assert_eq!(other.spec.subject, TriggerSubject::Any);
    assert_eq!(
        other.spec.controller_scope,
        TriggerControllerScope::OpponentOfSourceController
    );
    let unknown = ir::PlayerSet::OthersThan(ir::PlayerRef::Chosen);
    assert!(turn(&mut lowering, &step, &unknown).is_err());
    let others = ir::PlayerSet::OthersThan(ir::PlayerRef::AbilityController);
    assert!(turn(&mut lowering, &ir::TurnPoint::ExtraTurnBegins, &others).is_err());
}

#[test]
fn attached_controller_draw_step_keeps_the_turn_player_and_source_controller() {
    use super::super::CompilePath;
    use vizier_rules::{Operation, ProposalKind};
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = super::super::tests::probe_source(
        "Enchantment — Aura",
        "Enchant creature\nEnchanted creature gets +1/+1 for each card in its controller's hand.\nAt the beginning of the draw step of enchanted creature's controller, that player draws an additional card.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let trigger = card.abilities[2].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.subject, TriggerSubject::AttachedObject);
    assert_eq!(trigger.controller_scope, TriggerControllerScope::Any);
    assert_eq!(trigger.step, Some(TriggerStep::Draw));
    assert!(card.abilities[2].uses_attached_object);
    let program = &card.abilities[2].program;
    let [player] = program.parameters.as_slice() else {
        panic!("{program:?}")
    };
    assert!(program.operations.iter().any(|operation| matches!(operation,
        Operation::ProposeEvent { kind: ProposalKind::Draw, inputs } if inputs.first() == Some(player))));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

fn departure(objects: Filter) -> ir::EventSpec {
    ir::EventSpec::ZoneChange {
        objects,
        from: Some(ir::EventZone::Battlefield),
        to: ir::EventZone::Graveyard,
    }
}

fn permanent_union() -> Filter {
    Filter::AnyOf(vec![
        Filter::CardType(CardType::Artifact),
        Filter::CardType(CardType::Creature),
    ])
}

fn grouped_block(event: ir::PairEvent, others: Filter) -> ir::EventSpec {
    ir::EventSpec::Batch {
        event: Box::new(ir::EventSpec::Pair {
            event,
            objects: Filter::SameObject(ir::ObjectRef::Source),
            others,
        }),
        per: ir::BatchPer::Subject,
        count: None,
        including: None,
    }
}

#[test]
fn grouped_combat_keeps_one_source_and_the_counterpart_predicate() {
    let colors = Filter::AllOf(vec![
        Filter::CardType(CardType::Creature),
        Filter::AnyOf(vec![
            Filter::Color(ir::ManaColor::Black),
            Filter::Color(ir::ManaColor::Blue),
        ]),
    ]);
    for (filter, expected) in [
        (
            Filter::Subtype(SubType::Orc),
            TargetSpecPredicate::PermanentSubtype("Orc".into()),
        ),
        (
            colors,
            TargetSpecPredicate::PermanentColors(vec![
                crate::ManaColor::Blue,
                crate::ManaColor::Black,
            ]),
        ),
        (
            Filter::AllOf(vec![
                Filter::Color(ir::ManaColor::Black),
                Filter::CardType(CardType::Creature),
            ]),
            TargetSpecPredicate::PermanentColor(crate::ManaColor::Black),
        ),
    ] {
        let blocked = grouped_block(ir::PairEvent::BecomesBlockedBy, filter.clone());
        let blocks = grouped_block(ir::PairEvent::Blocks, filter);
        for events in [vec![blocked.clone(), blocks.clone()], vec![blocks, blocked]] {
            let trigger =
                lower_event(&mut Lowering::default(), &ir::EventSpec::AnyOf(events)).unwrap();
            assert!(trigger.reads_source);
            assert!(trigger.alternatives.is_empty());
            assert_eq!(trigger.spec.subject, TriggerSubject::Source);
            assert_eq!(trigger.spec.event, TriggerEventKind::BecomesBlocking);
            assert_eq!(
                trigger.spec.additional_events,
                [TriggerEventKind::BecomesBlocked]
            );
            assert_eq!(trigger.spec.object_filter, Some(expected.clone()));
        }
    }
}

#[test]
fn grouped_combat_refuses_unrepresented_counts_and_counterparts() {
    let mut event = grouped_block(ir::PairEvent::Blocks, Filter::Subtype(SubType::Orc));
    if let ir::EventSpec::Batch { count, .. } = &mut event {
        *count = Some((ir::Comparison::GreaterOrEqual, ir::Expr::Constant(2)));
    }
    assert!(lower_event(&mut Lowering::default(), &event).is_err());
    // The shared predicate tests the other creature of the pair.
    let event = grouped_block(ir::PairEvent::Blocks, Filter::Tapped);
    assert!(lower_event(&mut Lowering::default(), &event).is_ok());
    let mut event = grouped_block(ir::PairEvent::Blocks, Filter::Subtype(SubType::Orc));
    if let ir::EventSpec::Batch { per, .. } = &mut event {
        *per = ir::BatchPer::Whole;
    }
    assert!(lower_event(&mut Lowering::default(), &event).is_err());
    let mut event = grouped_block(ir::PairEvent::Blocks, Filter::Subtype(SubType::Orc));
    if let ir::EventSpec::Batch { including, .. } = &mut event {
        *including = Some(ir::ObjectRef::Source);
    }
    assert!(lower_event(&mut Lowering::default(), &event).is_err());
    let mut event = grouped_block(ir::PairEvent::Blocks, Filter::Subtype(SubType::Orc));
    if let ir::EventSpec::Batch { event, .. } = &mut event
        && let ir::EventSpec::Pair { objects, .. } = event.as_mut()
    {
        *objects = Filter::CardType(CardType::Creature);
    }
    assert!(lower_event(&mut Lowering::default(), &event).is_err());
}

#[test]
fn grouped_combat_normal_compile_emits_program_and_catalog_metadata() {
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"9c9b1871-e776-4373-ba89-e009131cb6f7","name":"Amphibious Kavu","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Kavu","oracle_text":"Whenever this creature blocks or becomes blocked by one or more blue and/or black creatures, this creature gets +3/+3 until end of turn.","power":"2","toughness":"2"}"#).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::super::CompilePath::Node);
    let card = result.unwrap();
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::CreateContinuousEffect,
                    ..
                }
            ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let trigger = catalog.abilities[0].trigger.as_ref().unwrap();
    assert_eq!(trigger.event, TriggerEventKind::BecomesBlocking);
    assert_eq!(
        trigger.additional_events,
        [TriggerEventKind::BecomesBlocked]
    );
    assert_eq!(trigger.subject, TriggerSubject::Source);
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn alternatives_share_one_event_and_keep_both_restrictions() {
    let source = Filter::SameObject(ir::ObjectRef::Source);
    let others = departure(Filter::AllOf(vec![
        permanent_union(),
        Filter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        Filter::Not(Box::new(source.clone())),
    ]));
    let either = ir::EventSpec::AnyOf(vec![others.clone(), departure(source)]);
    for (event, expected, exclude_source) in [
        (others, TriggerSubject::Any, true),
        (either, TriggerSubject::SourceOrMatching, false),
    ] {
        let trigger = lower_event(&mut Lowering::default(), &event).unwrap();
        assert!(trigger.alternatives.is_empty());
        assert_eq!(trigger.spec.subject, expected);
        assert_eq!(trigger.spec.exclude_source, exclude_source);
        assert_eq!(
            trigger.spec.controller_scope,
            TriggerControllerScope::SourceController
        );
        assert_eq!(
            trigger.spec.object_filter,
            Some(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Artifact,
                PermanentType::Creature
            ]))
        );
    }
}

#[test]
fn permanent_alternatives_accept_subtypes_and_mixed_lists() {
    for (choices, predicate) in [
        (
            vec![
                Filter::Subtype(SubType::Samurai),
                Filter::Subtype(SubType::Warrior),
            ],
            TargetSpecPredicate::PermanentSubtypes(vec!["Samurai".into(), "Warrior".into()]),
        ),
        (
            vec![
                Filter::CardType(CardType::Artifact),
                Filter::Subtype(SubType::Shrine),
            ],
            TargetSpecPredicate::PermanentTypesOrSubtypes {
                card_types: vec![PermanentType::Artifact],
                subtypes: vec!["Shrine".into()],
            },
        ),
    ] {
        let event = ir::EventSpec::Player {
            event: ir::PlayerEvent::EntersUnderControl,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            objects: Some(Filter::AnyOf(choices)),
        };
        let trigger = lower_event(&mut Lowering::default(), &event).unwrap();
        assert_eq!(trigger.spec.object_filter, Some(predicate));
        assert_eq!(
            trigger.spec.controller_scope,
            TriggerControllerScope::SourceController
        );
        assert!(trigger.alternatives.is_empty());
    }
}

#[test]
fn a_disjunction_cannot_drop_a_member_or_an_additional_requirement() {
    let empty = departure(Filter::AnyOf(Vec::new()));
    assert!(lower_event(&mut Lowering::default(), &empty).is_err());
    // Each member and each further requirement stays in the predicate.
    let types = |bits: u8| ObjectPredicate::CardTypes(bits);
    let artifact = PermanentType::Artifact.runtime_bit();
    let creature = PermanentType::Creature.runtime_bit();
    for (objects, required) in [
        (
            Filter::AnyOf(vec![Filter::CardType(CardType::Creature), Filter::Tapped]),
            vec![types(creature), ObjectPredicate::Tapped],
        ),
        (
            Filter::AllOf(vec![permanent_union(), Filter::CardType(CardType::Land)]),
            vec![
                types(artifact),
                types(creature),
                types(PermanentType::Land.runtime_bit()),
            ],
        ),
        (
            Filter::AllOf(vec![
                permanent_union(),
                Filter::Not(Box::new(Filter::Token)),
            ]),
            vec![types(artifact), types(creature), ObjectPredicate::Token],
        ),
    ] {
        let trigger = lower_event(&mut Lowering::default(), &departure(objects)).unwrap();
        let Some(TargetSpecPredicate::ObjectMatching {
            domain, predicate, ..
        }) = trigger.spec.object_filter
        else {
            panic!("the shared predicate");
        };
        assert_eq!(domain, vizier_content_magic::TargetObjectDomain::Permanent);
        let mut atoms = Vec::new();
        predicate.visit(&mut |node| atoms.push(node.clone()));
        for atom in required {
            let kept = atoms.contains(&atom)
                || matches!(atom, ObjectPredicate::CardTypes(bit) if atoms.iter().any(
                    |node| matches!(node, ObjectPredicate::CardTypes(mask) if mask & bit != 0)));
            assert!(kept, "{atom:?} in {predicate:?}");
        }
    }
}

#[test]
fn a_combat_pair_checks_the_other_creature_without_losing_its_controller() {
    let pair = |others| ir::EventSpec::Pair {
        event: ir::PairEvent::BecomesBlockedBy,
        objects: Filter::SameObject(ir::ObjectRef::Source),
        others,
    };
    let creature = Filter::CardType(CardType::Creature);
    let owned = Filter::OwnedBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    let event = pair(Filter::AllOf(vec![creature.clone(), owned.clone()]));
    let trigger = lower_event(&mut Lowering::default(), &event).unwrap();
    assert_eq!(trigger.spec.subject, TriggerSubject::CombatAttacker);
    assert!(matches!(
        trigger.spec.object_filter,
        Some(TargetSpecPredicate::PermanentCharacteristics {
            owner: TargetSpecOwnerRelation::SourceController,
            ..
        })
    ));
    let controlled = Filter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    for unsupported in [
        Filter::AllOf(vec![creature, controlled]),
        Filter::AllOf(vec![permanent_union(), owned]),
    ] {
        assert!(lower_event(&mut Lowering::default(), &pair(unsupported)).is_err());
    }
}

#[test]
fn a_keyword_on_the_entering_creature_is_required() {
    let text = "Whenever a creature with flying enters, you gain 1 life.";
    let card = super::super::tests::probe_source("Enchantment", text);
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&card, &crate::default_ruleset().unwrap());
    assert_eq!(path, super::super::CompilePath::Node);
    let compiled = result.unwrap();
    let trigger = compiled.abilities[0].spec.trigger.as_ref().unwrap();
    assert!(
        matches!(&trigger.object_filter, Some(TargetSpecPredicate::PermanentCharacteristics {
        required_types, required_keywords, ..
    }) if required_types == &[PermanentType::Creature] && required_keywords == &[crate::GrantedKeyword::Flying])
    );
}

#[test]
fn death_checks_the_destination_separately_from_the_departing_permanent() {
    let event = departure(Filter::AllOf(vec![
        Filter::Subtype(SubType::Elf),
        Filter::Not(Box::new(Filter::Token)),
        Filter::OwnedBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
    ]));
    let trigger = lower_event(&mut Lowering::default(), &event).unwrap().spec;
    assert_eq!(
        trigger.observation_condition,
        Some(TriggerObservationCondition::ToSourceControllersZone)
    );
    assert_eq!(trigger.controller_scope, TriggerControllerScope::Any);
    assert!(
        matches!(trigger.object_filter, Some(TargetSpecPredicate::PermanentCharacteristics {
        nontoken: true, owner: TargetSpecOwnerRelation::Any, required_subtypes, ..
    }) if required_subtypes == ["Elf"])
    );
    // The departing permanent's snapshot answers for its keywords.
    let flying = departure(Filter::AllOf(vec![
        Filter::CardType(CardType::Creature),
        Filter::HasKeyword(ir::Keyword::Flying),
    ]));
    let trigger = lower_event(&mut Lowering::default(), &flying).unwrap().spec;
    assert!(matches!(
        trigger.object_filter,
        Some(TargetSpecPredicate::ObjectMatching { .. })
    ));
}

/// The snapshot answers for an attack, for a block and for "modified" (rule
/// 603.10a).
#[test]
fn a_departure_reads_the_relations_of_its_snapshot() {
    let with = |filter| {
        let objects = Filter::AllOf(vec![Filter::CardType(CardType::Creature), filter]);
        lower_event(&mut Lowering::default(), &departure(objects))
    };
    for relation in [Filter::Attacking, Filter::Blocking, Filter::Modified] {
        for filter in [relation.clone(), Filter::Not(Box::new(relation.clone()))] {
            assert!(with(filter.clone()).is_ok(), "{filter:?}");
        }
    }
}

/// The controller and "another" stay with the trigger, which compares them
/// with the observer across the event.
#[test]
fn a_shared_predicate_leaves_the_observer_relations_to_the_trigger() {
    let objects = Filter::AllOf(vec![
        Filter::Not(Box::new(Filter::SameObject(ir::ObjectRef::Source))),
        Filter::CardType(CardType::Creature),
        Filter::Not(Box::new(Filter::Subtype(SubType::Spirit))),
        Filter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
    ]);
    let trigger = lower_event(&mut Lowering::default(), &departure(objects))
        .unwrap()
        .spec;
    assert!(trigger.exclude_source);
    assert_eq!(
        trigger.controller_scope,
        TriggerControllerScope::SourceController
    );
    let Some(TargetSpecPredicate::ObjectMatching {
        predicate, inputs, ..
    }) = trigger.object_filter
    else {
        panic!("the shared predicate");
    };
    assert_eq!(
        inputs,
        [crate::TargetSpecPredicateInput::Subtype(
            "Spirit".to_owned()
        )]
    );
    assert_eq!(
        predicate,
        ObjectPredicate::All(vec![
            ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
            ObjectPredicate::Not(Box::new(ObjectPredicate::Subtype(0))),
        ])
    );
}

#[test]
fn damage_to_a_player_uses_the_host_contract_for_each_attachment() {
    let event = |players| {
        ir::EventSpec::Damage(ir::DamageEvent {
            source_kind: ir::ObjectKind::Permanent,
            sources: Filter::SameObject(ir::ObjectRef::AttachedTo(Box::new(ir::ObjectRef::Source))),
            recipients: ir::DamageRecipients::Players(players),
            kind: ir::DamageKind::Combat,
            grouping: ir::DamageGrouping::SourceRecipient,
            subject: ir::DamageSubject::Source,
        })
    };
    let all = event(ir::PlayerSet::All);
    let opponents = event(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController));
    let mut lowering = Lowering::default();
    assert!(lower_event(&mut lowering, &all).is_err());
    lowering.host = Some(Host::EquippedCreature);
    let equipment = lower_event(&mut lowering, &all).unwrap().spec;
    assert_eq!(
        equipment.subject,
        TriggerSubject::AttachedCombatDamageRecipient
    );
    assert_eq!(equipment.controller_scope, TriggerControllerScope::Any);
    let damaged = |players, kind| {
        TriggerSubject::MatchingDamage(DamageWatch {
            grouping: DamageWatchGrouping::EachPair,
            players,
            permanents: false,
            recorded: vizier_content_magic::DamageRecorded::Nothing,
            kind,
            dealer: DamageDealer::AttachedHost,
        })
    };
    let equipment = lower_event(&mut lowering, &opponents).unwrap().spec;
    assert_eq!(
        equipment.subject,
        damaged(DamagedPlayers::Opponents, DamageKindFilter::Combat)
    );
    lowering.host = Some(Host::Typed(PermanentType::Creature));
    let aura = lower_event(&mut lowering, &opponents).unwrap().spec;
    assert_eq!(aura.subject, TriggerSubject::AttachedCreatureCombatDamage);
    assert_eq!(
        aura.controller_scope,
        TriggerControllerScope::SourceController
    );
    assert_eq!(
        aura.object_filter,
        Some(TargetSpecPredicate::OpponentPlayer)
    );
    let mut any_damage = all.clone();
    if let ir::EventSpec::Damage(damage) = &mut any_damage {
        damage.kind = ir::DamageKind::Any;
    }
    let aura = lower_event(&mut lowering, &any_damage).unwrap();
    assert_eq!(aura.spec.subject, TriggerSubject::AttachedCreatureDamage);
    assert_eq!(
        aura.spec.controller_scope,
        TriggerControllerScope::SourceController
    );
    lowering.host = Some(Host::EquippedCreature);
    let equipment = lower_event(&mut lowering, &any_damage).unwrap().spec;
    assert_eq!(
        equipment.subject,
        damaged(DamagedPlayers::Any, DamageKindFilter::Any)
    );
    lowering.host = Some(Host::Typed(PermanentType::Creature));
    if let ir::EventSpec::Damage(damage) = &mut any_damage {
        damage.grouping = ir::DamageGrouping::SourceController;
    }
    assert!(lower_event(&mut lowering, &any_damage).is_err());
}

#[test]
fn attached_damage_recipient_discards_two_in_normal_compilation() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, Operation};

    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut source = super::super::tests::probe_source(
        "Enchantment — Aura",
        "Enchant creature\nEnchanted creature gets +3/+3 and has flying.\nWhenever enchanted creature deals damage to a player, that player discards two cards.",
    );
    source.keywords = vec!["Enchant".into()];
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability
                .spec
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.event == TriggerEventKind::Damage)
        })
        .unwrap();
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.subject, TriggerSubject::AttachedObject);
    assert!(ability.spec.targets.is_empty());
    assert_eq!(
        ability.trigger_captures.as_deref(),
        Some(&[crate::TriggerCapture::DefendingPlayer][..])
    );
    assert!(matches!(ability.program.operations.as_slice(), [
        Operation::ConstInt { out: count, value: 2 },
        Operation::ApplyAction { kind: ActionKind::TargetHandDiscardByChooser, inputs, .. },
        Operation::Return,
    ] if inputs.as_slice() == [ability.program.parameters[0], ability.program.parameters[0], *count]));
    let event = ir::EventSpec::Damage(ir::DamageEvent {
        source_kind: ir::ObjectKind::Permanent,
        sources: Filter::SameObject(ir::ObjectRef::AttachedTo(Box::new(ir::ObjectRef::Source))),
        recipients: ir::DamageRecipients::Players(ir::PlayerSet::All),
        kind: ir::DamageKind::Any,
        grouping: ir::DamageGrouping::SourceRecipient,
        subject: ir::DamageSubject::Source,
    });
    let mut lowering = Lowering::default();
    lowering.host = Some(Host::Typed(PermanentType::Creature));
    let mut observer = lower_event(&mut lowering, &event).unwrap();
    let mut body = super::super::NodeBody::from_program(ability.program.clone());
    body.event_player = Some(body.program.parameters[0]);
    if let Operation::ConstInt { value, .. } = &mut body.program.operations[0] {
        *value = 3;
    } else {
        panic!("expected fixed discard count");
    }
    let syntax: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind":"Triggered", "args":{
            "announcement":{"modes":null,"targets":[]}, "body":{"instructions":[]},
            "event":{"Damage":{"source_kind":"Permanent","sources":{"kind":"SameObject","args":{"kind":"Source"}},
                "recipients":{"Players":{"kind":"All"}},"kind":"Any","grouping":"SourceRecipient","subject":"Source"}},
            "intervening_if":null,"limits":{"per_turn":null,"total":null}
        }
    })).unwrap();
    assert!(
        observer
            .check_damage_inputs(&mut lowering, &syntax, &body)
            .is_err()
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn a_spell_cast_observer_tests_the_spell_and_its_targets_together() {
    let event = |zone| ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        spells: Filter::AllOf(vec![
            Filter::AnyOf(vec![
                Filter::CardType(CardType::Instant),
                Filter::CardType(CardType::Sorcery),
            ]),
            Filter::TargetsAny(Box::new(ir::Recipients::Objects(ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(zone),
                kind: ir::ObjectKind::Permanent,
                filter: Filter::CardType(CardType::Creature),
            }))),
        ]),
    };
    let mut lowering = Lowering::default();
    let cast = event(ir::EventZone::Battlefield);
    let trigger = lower_event(&mut lowering, &cast).unwrap().spec;
    assert_eq!(
        trigger.controller_scope,
        TriggerControllerScope::SourceController
    );
    assert_eq!(
        trigger.object_filter,
        Some(TargetSpecPredicate::SpellCardTypes(vec![
            "Instant".into(),
            "Sorcery".into()
        ]))
    );
    assert_eq!(
        trigger.observation_condition,
        Some(TriggerObservationCondition::SpellTargetsPermanentTypes(
            vec![PermanentType::Creature]
        ))
    );
    assert!(lower_event(&mut lowering, &event(ir::EventZone::Graveyard)).is_err());
    lowering.zones = Some(vec![AbilityZone::Graveyard]);
    assert!(lower_event(&mut lowering, &cast).is_err());
}

#[test]
fn battlefield_entry_actor_preserves_subtype_and_refuses_other_scopes() {
    let filter = Filter::Subtype(SubType::Swamp);
    let event: ir::EventSpec = serde_json::from_value(serde_json::json!({"Player":{"event":"PutsOntoBattlefield","objects":{"kind":"Subtype","args":"Swamp"},"players":{"kind":"All"}}})).unwrap();
    let mut lowering = Lowering::default();
    lowering.zones = Some(vec![crate::AbilityZone::Battlefield]);
    let trigger = player_event_trigger(
        &mut lowering,
        &event,
        ir::PlayerEvent::PutsOntoBattlefield,
        &ir::PlayerSet::All,
        Some(&filter),
    )
    .unwrap();
    assert_eq!(
        trigger.spec.object_filter,
        Some(TargetSpecPredicate::PermanentSubtype("Swamp".into()))
    );
    assert_eq!(
        trigger.captures,
        Some(vec![crate::TriggerCapture::BattlefieldEntryActor])
    );
    assert!(
        player_event_trigger(
            &mut lowering,
            &event,
            ir::PlayerEvent::PutsOntoBattlefield,
            &ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            Some(&filter)
        )
        .is_err()
    );
}

#[test]
fn state_keyword_and_controller_life_bind_only_the_observed_source() {
    use serde_json::json;
    let keyword = json!({"ObjectBecomes":{"kind":"AllOf","args":[
        {"kind":"HasKeyword","args":{"kind":"Flying"}},
        {"kind":"SameObject","args":{"kind":"Source"}}
    ]}});
    let mut life = json!({"State":{"condition":{"kind":"ExistsPlayer","args":{
        "players":{"kind":"One","args":{"kind":"AbilityController"}},"binding":0,
        "condition":{"kind":"Compare","args":{"left":{"kind":"PlayerNumber","args":{
            "number":"Life","player":{"kind":"Bound","args":0}}},
            "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":30}}}}}
    }}}});
    let event: ir::EventSpec = serde_json::from_value(keyword.clone()).unwrap();
    let mut lowering = Lowering::default();
    let observed = lower_event(&mut lowering, &event).unwrap();
    assert_eq!(
        observed.spec.observation_condition,
        Some(TriggerObservationCondition::SourceHasKeyword(
            crate::GrantedKeyword::Flying
        ))
    );
    assert!(super::super::event_subject::Role::of(&observed).identifies_source());
    let event: ir::EventSpec = serde_json::from_value(life.clone()).unwrap();
    let observed = lower_event(&mut lowering, &event).unwrap();
    assert!(matches!(observed.spec.observation_condition,
        Some(TriggerObservationCondition::PermanentSet(crate::EffectCondition::Not(inner)))
        if matches!(inner.as_ref(), crate::EffectCondition::SourceControllerLifeAtMost(29))));
    life["State"]["condition"]["args"]["binding"] = json!(1);
    let wrong_player: ir::EventSpec = serde_json::from_value(life).unwrap();
    assert!(lower_event(&mut lowering, &wrong_player).is_err());
    let mut wrong_subject = keyword;
    wrong_subject["ObjectBecomes"]["args"][1]["args"]["kind"] = json!("EventSubject");
    let wrong_subject: ir::EventSpec = serde_json::from_value(wrong_subject).unwrap();
    assert!(lower_event(&mut lowering, &wrong_subject).is_err());
}

#[test]
fn flip_action_requires_the_controller_and_the_bound_source() {
    use super::super::bindings::{Bindings, Scope};
    let original = serde_json::json!({"kind":"Keyword","args":{
        "actor":{"kind":"One","args":{"kind":"AbilityController"}},
        "action":{"Flip":{"object":{"kind":"Source"}}}
    }});
    let operation: ir::Operation = serde_json::from_value(original.clone()).unwrap();
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    super::super::operation::lower_operation(&mut Lowering::default(), &mut scope, &operation)
        .unwrap();
    let program = scope
        .emitter
        .finish(vizier_rules::ProgramKind::TriggerResolution);
    assert!(matches!(program.operations.as_slice(), [
        vizier_rules::Operation::ApplyAction { kind: vizier_rules::ActionKind::FlipObject, inputs, continuation_slot: None, item_bound: 1 },
        vizier_rules::Operation::Return,
    ] if inputs == &program.parameters));
    for change_actor in [true, false] {
        let mut value = original.clone();
        if change_actor {
            value["args"]["actor"]["args"]["kind"] = serde_json::json!("Active");
        } else {
            value["args"]["action"]["Flip"]["object"]["kind"] = serde_json::json!("EventSubject");
        }
        let operation: ir::Operation = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            bindings: Bindings::with_source(),
            ..Scope::default()
        };
        assert!(
            super::super::operation::lower_operation(
                &mut Lowering::default(),
                &mut scope,
                &operation
            )
            .is_err()
        );
    }
}

#[test]
fn chosen_color_state_sacrifice_compiles_to_typed_program() {
    use super::super::CompilePath;
    use vizier_rules::{ActionKind, Operation};
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"8353f834-678a-4fa1-857a-8bfdfb8d6378","name":"Lurebound Scarecrow","layout":"normal","mana_cost":"{3}","type_line":"Artifact Creature — Scarecrow","oracle_text":"As this creature enters, choose a color.\nWhen you control no permanents of the chosen color, sacrifice this creature.","power":"4","toughness":"4"}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let trigger = card.abilities[1].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, TriggerEventKind::StateTrigger);
    let Some(TriggerObservationCondition::PermanentSet(crate::EffectCondition::Not(guard))) =
        &trigger.observation_condition
    else {
        panic!("{trigger:?}")
    };
    let crate::EffectCondition::ObjectSetNonEmpty(selector) = guard.as_ref() else {
        panic!("{guard:?}")
    };
    assert_eq!(
        selector.controller,
        Some(crate::EffectRecipient::AbilityController)
    );
    assert_eq!(
        selector.color,
        Some(crate::PermanentSetColor::SourceChosenColor { slot: 0 })
    );
    assert!(selector.permanent_types.is_empty());
    assert!(
        card.abilities[1]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::SacrificeObject,
                    ..
                }
            ))
    );
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::ChooseEntryValue,
                    ..
                }
            ))
    );
    let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &rules).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
}

#[test]
fn chosen_color_state_requires_its_own_unique_entry_choice() {
    let event: ir::EventSpec = serde_json::from_value(serde_json::json!({"State":{"condition":{"kind":"Compare","args":{
        "left":{"kind":"CountObjects","args":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[{"kind":"Chosen","args":"Color"},{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}]}}}},
        "test":{"kind":"Compare","args":{"comparison":"Equal","value":{"kind":"Constant","args":0}}}
    }}}})).unwrap();
    let mut lowering = Lowering::default();
    assert!(lower_event(&mut lowering, &event).is_err());
    lowering.entry_value = Some(super::super::replacement::EntryChoice::Single(
        crate::EntryValueKind::Opponent,
    ));
    assert!(lower_event(&mut lowering, &event).is_err());
    lowering.entry_value = Some(super::super::replacement::EntryChoice::Single(
        crate::EntryValueKind::Color,
    ));
    assert!(lower_event(&mut lowering, &event).is_ok());
}

#[test]
fn psychic_allergy_chosen_color_count_compiles_normally() {
    use super::super::CompilePath;
    use vizier_rules::{Operation, ProposalKind, QueryKind};
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"58e0cc31-7f7c-4cea-9453-d377a039da36","name":"Psychic Allergy","layout":"normal","mana_cost":"{3}{U}{U}","type_line":"Enchantment","oracle_text":"As this enchantment enters, choose a color.\nAt the beginning of each opponent's upkeep, this enchantment deals X damage to that player, where X is the number of nontoken permanents of the chosen color they control.\nAt the beginning of your upkeep, destroy this enchantment unless you sacrifice two Islands."}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = &card.abilities[1];
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::OpponentOfSourceController
    );
    assert!(ability.program.operations.iter().any(|op| matches!(op, Operation::ConstInt { value, .. } if *value == crate::CharacteristicCount::ActivePlayerChosenColorNontokenPermanents.runtime_tag())));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::ObjectCharacteristicCount,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            ..
        }
    )));
    let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &rules).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
}

#[test]
fn chosen_color_count_requires_turn_subject_and_unique_color_choice() {
    use super::super::bindings::{Bindings, EventPlayer, Resolution, Scope};
    let expression: ir::Expr = serde_json::from_value(serde_json::json!({
        "kind":"CountObjects", "args":{"kind":"Zone","args":{
            "scope":{"Shared":"Battlefield"}, "kind":"Permanent", "filter":{"kind":"AllOf","args":[
                {"kind":"Chosen","args":"Color"},
                {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"EventSubject"}}},
                {"kind":"Not","args":{"kind":"Token"}}
            ]}
        }}
    }))
    .unwrap();
    let mut lowering = Lowering::default();
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        resolution: Resolution::Triggered,
        event_player: EventPlayer::TurnPlayer,
        ..Scope::default()
    };
    assert!(super::super::values::lower_int(&mut lowering, &mut scope, &expression).is_err());
    lowering.entry_value = Some(super::super::replacement::EntryChoice::Single(
        crate::EntryValueKind::Color,
    ));
    scope.event_player = EventPlayer::Unavailable;
    assert!(super::super::values::lower_int(&mut lowering, &mut scope, &expression).is_err());
    scope.event_player = EventPlayer::TurnPlayer;
    assert!(super::super::values::lower_int(&mut lowering, &mut scope, &expression).is_ok());
    // The remaining members of the filter are ordinary predicates.
    let mut tokens = serde_json::to_value(&expression).unwrap();
    tokens["args"]["args"]["filter"]["args"][2] = serde_json::json!({"kind":"Token"});
    let tokens: ir::Expr = serde_json::from_value(tokens).unwrap();
    assert!(super::super::values::lower_int(&mut lowering, &mut scope, &tokens).is_ok());
}

#[test]
fn controlled_enchanted_combat_damage_binds_recipient_and_controller() {
    use super::super::CompilePath;
    use vizier_rules::{ActionKind, Operation, ProposalKind};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"97f9b82f-b3cf-44ff-9abc-2d92d7cbaa27", "name":"Ellivere of the Wild Court",
        "layout":"normal", "mana_cost":"{2}{G}{W}", "type_line":"Legendary Creature — Human Knight",
        "power":"4", "toughness":"4", "keywords":["Role token"],
        "oracle_text":"Whenever Ellivere enters or attacks, create a Virtuous Role token attached to another target creature you control. (If you control another Role on it, put that one into the graveyard. Enchanted creature gets +1/+1 for each enchantment you control.)\nWhenever an enchanted creature you control deals combat damage to a player, draw a card."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|a| {
            a.spec.trigger.as_ref().is_some_and(|t| {
                t.subject == TriggerSubject::ControlledEnchantedCreatureCombatDamage
            })
        })
        .unwrap();
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(
        trigger.controller_scope,
        TriggerControllerScope::SourceController
    );
    assert_eq!(trigger.object_filter, Some(TargetSpecPredicate::Player));
    let controller = vizier_content_magic::trigger_controller_parameter(&ability.program).unwrap();
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs,
        } if inputs.first() == Some(&controller)
    )));
    assert!(
        card.abilities
            .iter()
            .any(|a| a.program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::TokenCreationAttached,
                    ..
                }
            )))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn controlled_enchanted_combat_damage_keeps_changed_operands_apart() {
    let value = serde_json::json!({"Damage":{
        "source_kind":"Permanent", "sources":{"kind":"AllOf","args":[
            {"kind":"CardType","args":"Creature"}, {"kind":"State","args":"Enchanted"},
            {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}]},
        "recipients":{"Players":{"kind":"All"}}, "kind":"Combat", "grouping":"SourceRecipient", "subject":"Source"
    }});
    let event: ir::EventSpec = serde_json::from_value(value.clone()).unwrap();
    let trigger = lower_event(&mut Lowering::default(), &event).unwrap();
    assert_eq!(
        trigger.spec.subject,
        TriggerSubject::ControlledEnchantedCreatureCombatDamage
    );
    // The shared predicate states any other source or recipient.
    for (pointer, replacement) in [
        (
            "/Damage/sources/args/2",
            serde_json::json!({"kind":"CardType","args":"Creature"}),
        ),
        ("/Damage/kind", serde_json::json!("Any")),
        (
            "/Damage/recipients",
            serde_json::json!({"Players":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}}}),
        ),
    ] {
        let mut changed = value.clone();
        *changed.pointer_mut(pointer).unwrap() = replacement;
        let event: ir::EventSpec = serde_json::from_value(changed).unwrap();
        let trigger = lower_event(&mut Lowering::default(), &event).unwrap();
        assert_ne!(
            trigger.spec.subject,
            TriggerSubject::ControlledEnchantedCreatureCombatDamage,
            "{pointer}"
        );
    }
}

#[test]
fn jihad_chosen_player_and_color_compile_to_live_conditions() {
    use super::super::CompilePath;
    use vizier_rules::{ActionKind, Operation};
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"b18b9869-8490-4875-a5bb-484c3299f2c5","name":"Jihad","layout":"normal","mana_cost":"{W}{W}{W}","type_line":"Enchantment","oracle_text":"As this enchantment enters, choose a color and an opponent.\nWhite creatures get +2/+1 as long as the chosen player controls a nontoken permanent of the chosen color.\nWhen the chosen player controls no nontoken permanents of the chosen color, sacrifice this enchantment."}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 3);
    assert_eq!(
        crate::decode_static_operation(&card.abilities[0].program).unwrap(),
        crate::StaticOperation::EntersChooseValues {
            choices: vec![
                crate::EntryValueKind::Color,
                crate::EntryValueKind::Opponent
            ]
        }
    );
    let selector = card.abilities[1].static_selector.as_ref().unwrap();
    assert_eq!(selector.permanent_types, [crate::PermanentType::Creature]);
    assert_eq!(selector.color, Some(crate::ManaColor::White));
    assert!(matches!(
        crate::decode_static_operation(&card.abilities[1].program),
        Ok(crate::StaticOperation::ModifyPowerToughness {
            power: 2,
            toughness: 1,
            keyword: None
        })
    ));
    let Some(crate::EffectCondition::ObjectSetNonEmpty(guard)) =
        &card.abilities[1].static_condition
    else {
        panic!("static condition")
    };
    assert_eq!(
        guard.controller,
        Some(crate::EffectRecipient::ChosenPlayer { slot: 0 })
    );
    assert_eq!(
        guard.color,
        Some(crate::PermanentSetColor::SourceChosenColor { slot: 0 })
    );
    assert!(guard.nontoken);
    let trigger = card.abilities[2].spec.trigger.as_ref().unwrap();
    let Some(TriggerObservationCondition::PermanentSet(crate::EffectCondition::Not(guard))) =
        &trigger.observation_condition
    else {
        panic!("state condition")
    };
    let crate::EffectCondition::ObjectSetNonEmpty(guard) = guard.as_ref() else {
        panic!("state selector")
    };
    assert_eq!(
        guard.controller,
        Some(crate::EffectRecipient::ChosenPlayer { slot: 0 })
    );
    assert_eq!(
        guard.color,
        Some(crate::PermanentSetColor::SourceChosenColor { slot: 0 })
    );
    assert!(guard.nontoken);
    assert!(
        card.abilities[2]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::SacrificeObject,
                    ..
                }
            ))
    );
    let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &rules).unwrap();
    let condition = catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.static_contributions)
        .find_map(|contribution| contribution.condition.as_ref())
        .unwrap();
    assert!(!condition.negated);
    assert_eq!(
        condition.predicate.controller,
        Some(crate::PermanentSetController::SourceChosenPlayer { slot: 0 })
    );
    assert_eq!(
        condition.predicate.color,
        Some(crate::PermanentSetColor::SourceChosenColor { slot: 0 })
    );
    assert!(condition.predicate.nontoken);
    let observed = catalog
        .abilities
        .iter()
        .filter_map(|ability| ability.trigger.as_ref())
        .find_map(|trigger| {
            if let Some(vizier_content_magic::TriggerObservationCondition::PermanentSet(
                condition,
            )) = &trigger.observation_condition
            {
                Some(condition)
            } else {
                None
            }
        })
        .unwrap();
    assert!(observed.negated);
    assert_eq!(observed.predicate, condition.predicate);
    vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
}

#[test]
fn chosen_player_color_state_requires_both_entry_choices() {
    let json = serde_json::json!({"State":{"condition":{"kind":"Compare","args":{
        "left":{"kind":"CountObjects","args":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[{"kind":"Chosen","args":"Color"},{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"Chosen"}}},{"kind":"Not","args":{"kind":"Token"}}]}}}},
        "test":{"kind":"Compare","args":{"comparison":"Equal","value":{"kind":"Constant","args":0}}}
    }}}});
    let event: ir::EventSpec = serde_json::from_value(json.clone()).unwrap();
    let mut lowering = Lowering::default();
    assert!(lower_event(&mut lowering, &event).is_err());
    lowering.entry_value = Some(super::super::replacement::EntryChoice::Single(
        crate::EntryValueKind::Color,
    ));
    assert!(lower_event(&mut lowering, &event).is_err());
    lowering.entry_value = Some(super::super::replacement::EntryChoice::ColorAndOpponent);
    assert!(lower_event(&mut lowering, &event).is_ok());
    let mut conflicting = json;
    conflicting["State"]["condition"]["args"]["left"]["args"]["args"]["filter"]["args"]
        .as_array_mut().unwrap().push(serde_json::json!({"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}));
    let event: ir::EventSpec = serde_json::from_value(conflicting).unwrap();
    assert!(lower_event(&mut lowering, &event).is_err());
}

#[test]
fn grouped_token_combat_damage_keeps_recipient_and_total() {
    let value = serde_json::json!({"Damage":{
        "source_kind":"Permanent", "sources":{"kind":"AllOf","args":[
            {"kind":"CardType","args":"Creature"}, {"kind":"Token"},
            {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}
        ]}, "recipients":{"Players":{"kind":"All"}}, "kind":"Combat",
        "grouping":"Recipient", "subject":"Source"
    }});
    let event: ir::EventSpec = serde_json::from_value(value.clone()).unwrap();
    let trigger = lower_event(&mut Lowering::default(), &event).unwrap();
    assert_eq!(
        trigger.spec.subject,
        TriggerSubject::ControlledCreatureTokensCombatDamage
    );
    assert_eq!(
        trigger.spec.controller_scope,
        TriggerControllerScope::SourceController
    );
    assert_eq!(
        trigger.spec.object_filter,
        Some(TargetSpecPredicate::Player)
    );
    for (path, replacement) in [
        ("/Damage/grouping", serde_json::json!("SourceRecipient")),
        ("/Damage/kind", serde_json::json!("Any")),
        ("/Damage/sources/args/1", serde_json::json!({"kind":"Any"})),
        (
            "/Damage/recipients",
            serde_json::json!({"Players":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}}}),
        ),
    ] {
        let mut changed = value.clone();
        *changed.pointer_mut(path).unwrap() = replacement;
        let event: ir::EventSpec = serde_json::from_value(changed).unwrap();
        if let Ok(other) = lower_event(&mut Lowering::default(), &event) {
            assert_ne!(
                other.spec.subject,
                TriggerSubject::ControlledCreatureTokensCombatDamage
            );
        }
    }
}

#[test]
fn grouped_token_combat_damage_draw_binds_controller() {
    let ability: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind":"Triggered", "args":{
            "announcement":{"modes":null,"targets":[]},
            "body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,
                "operation":{"kind":"Draw","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Constant","args":1}}}}}]},
            "event":{"Damage":{"source_kind":"Permanent","sources":{"kind":"AllOf","args":[
                {"kind":"CardType","args":"Creature"},{"kind":"Token"},
                {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}
            ]},"recipients":{"Players":{"kind":"All"}},"kind":"Combat","grouping":"Recipient","subject":"Source"}},
            "intervening_if":null,"limits":{"per_turn":null,"total":null}
        }
    })).unwrap();
    let node = super::super::frame::lower_ability(&mut Lowering::default(), &ability).unwrap();
    if let super::super::NodeAbility::Triggered(triggered) = node {
        assert_eq!(
            triggered.trigger.spec.subject,
            TriggerSubject::ControlledCreatureTokensCombatDamage
        );
        assert_eq!(
            triggered.body.program,
            vizier_content_magic::convert_program::token_damage_draw()
        );
    } else {
        panic!("triggered ability expected");
    }
}

fn entry_or_face_up_ability() -> ir::Ability {
    serde_json::from_str(r#"{"args":{"announcement":{"modes":null,"targets":[]},"body":{"instructions":[{"args":{"operation":{"args":{"placements":[{"amount":{"args":1,"kind":"Constant"},"kind":{"PowerToughness":[1,1]},"recipients":{"args":{"args":{"kind":"EventSubject"},"kind":"One"},"kind":"Objects"},"selection":null}]},"kind":"PutCounters"},"result":4294967295},"kind":"Effect"}]},"event":{"AnyOf":[{"Object":{"event":"TurnsFaceUp","objects":{"args":[{"args":"Detective","kind":"Subtype"},{"args":{"args":{"kind":"AbilityController"},"kind":"One"},"kind":"ControlledBy"}],"kind":"AllOf"}}},{"Player":{"event":"EntersUnderControl","objects":{"args":[{"args":"Detective","kind":"Subtype"},{"args":{"args":{"kind":"AbilityController"},"kind":"One"},"kind":"ControlledBy"}],"kind":"AllOf"},"players":{"kind":"All"}}}]},"intervening_if":null,"limits":{"per_turn":null,"total":null},"resolution_exception":null},"kind":"Triggered"}"#).unwrap()
}

#[test]
fn entry_and_face_up_require_two_independent_permanent_observers() {
    let ability = entry_or_face_up_ability();
    let ir::Ability::Triggered { event, .. } = &ability else {
        panic!("trigger")
    };
    let trigger = lower_event(&mut Lowering::default(), event).unwrap();
    assert!(super::super::event_subject::entry_and_face_up(&trigger));
    for spec in std::iter::once(&trigger.spec).chain(&trigger.alternatives) {
        let capture = super::super::event_subject::entry_and_face_up_capture(spec);
        if spec.event == TriggerEventKind::ZoneChange {
            assert_eq!(capture, &[crate::TriggerCapture::ZoneChangeSuccessor]);
        } else {
            assert_eq!(spec.event, TriggerEventKind::TurnsFaceUp);
            assert!(capture.is_empty());
        }
    }
    let ir::EventSpec::AnyOf(events) = event else {
        panic!("alternatives")
    };
    let reversed = ir::EventSpec::AnyOf(events.iter().cloned().rev().collect());
    let trigger = lower_event(&mut Lowering::default(), &reversed).unwrap();
    assert!(super::super::event_subject::entry_and_face_up(&trigger));

    let mut unrelated = serde_json::to_value(&ability).unwrap();
    unrelated["args"]["event"]["AnyOf"][0] = serde_json::json!({"Player":{
        "event":"Draws", "players":{"kind":"All"}, "objects":null
    }});
    let unrelated: ir::Ability = serde_json::from_value(unrelated).unwrap();
    assert!(super::super::frame::lower_ability(&mut Lowering::default(), &unrelated).is_err());

    // A third observer, or a source-only face-up observer, does not establish
    // that every event supplies the described object.
    let mut third = trigger.clone();
    third.alternatives.push(third.spec.clone());
    assert!(!super::super::event_subject::entry_and_face_up(&third));
    let mut wrong_subject = trigger;
    if wrong_subject.spec.event == TriggerEventKind::TurnsFaceUp {
        wrong_subject.spec.subject = TriggerSubject::Source;
    } else {
        wrong_subject.alternatives[0].subject = TriggerSubject::Source;
    }
    assert!(!super::super::event_subject::entry_and_face_up(
        &wrong_subject
    ));
}

#[test]
fn pilfered_proof_normal_compilation_keeps_each_event_object_without_targets() {
    use vizier_rules::{Operation, ValueType};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"68d3084b-0f4b-44a6-8954-6ebaf1db9269",
        "name":"Case of the Pilfered Proof", "layout":"case", "mana_cost":"{1}{W}",
        "type_line":"Enchantment — Case",
        "oracle_text":"Whenever a Detective you control enters or is turned face up, put a +1/+1 counter on it.\nTo solve — You control three or more Detectives. (If unsolved, solve at the beginning of your end step.)\nSolved — If one or more tokens would be created under your control, those tokens plus a Clue token are created instead. (It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")"
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let find = |event| {
        card.abilities
            .iter()
            .find(|ability| {
                ability
                    .spec
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.event == event)
            })
            .unwrap()
    };
    let entry = find(TriggerEventKind::ZoneChange);
    let face_up = find(TriggerEventKind::TurnsFaceUp);
    assert_eq!(
        entry.trigger_captures.as_deref(),
        Some(&[crate::TriggerCapture::ZoneChangeSuccessor][..])
    );
    assert_eq!(face_up.trigger_captures.as_deref(), Some(&[][..]));
    assert!(entry.spec.targets.is_empty());
    assert!(face_up.spec.targets.is_empty());
    assert_eq!(entry.program, face_up.program);
    let program = &entry.program;
    assert!(
        program
            .parameters
            .iter()
            .any(|p| p.value_type == ValueType::Object)
    );
    let observed = program
        .operations
        .iter()
        .find_map(|operation| {
            let Operation::AsTarget { out, input } = operation else {
                return None;
            };
            (program.parameters.contains(input) && input.value_type == ValueType::Object)
                .then_some(*out)
        })
        .expect("the event object is converted for this instruction");
    assert!(
        program
            .operations
            .iter()
            .any(|operation| matches!(operation,
        Operation::ProposeEvent { kind: vizier_rules::ProposalKind::CounterChange, inputs }
            if inputs.first() == Some(&observed)))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
