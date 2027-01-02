//! The top card of a library as the object of a move.
use super::bindings::{Extent, Scope};
use super::context::Lowering;
use super::objects::Objects;
use super::tests::{audit, probe_source};
use super::{CompilePath, library_top};
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Operation, Program, ProposalKind, Register, ValueType, choice_prefix,
};

/// The program of a one-ability card, checked with its catalog.
fn program(type_line: &str, oracle_text: &str) -> Program {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(type_line, oracle_text);
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    let program = card.abilities[0].program.clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    program
}

fn has_life_change(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        matches!(operation, Operation::ProposeEvent { kind: ProposalKind::LifeChange, .. })
        || matches!(operation, Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } if has_life_change(operations))
        || matches!(operation, Operation::If { then_operations, else_operations, .. } if has_life_change(then_operations) || has_life_change(else_operations))
    })
}

#[test]
fn revealed_top_card_value_is_read_before_its_move() {
    let text = "Whenever a Ninja you control deals combat damage to a player, reveal the top card of your library and put that card into your hand. Each opponent loses life equal to that card's mana value.";
    let program = program("Creature — Human Ninja", text);
    let source = probe_source("Creature — Human Ninja", text);
    let rules = crate::default_ruleset().unwrap();
    let card = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source, &rules)
        .unwrap();
    let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::Damage);
    assert_eq!(
        trigger.object_filter,
        Some(crate::TargetSpecPredicate::Player)
    );
    assert_eq!(
        trigger.observation_condition,
        Some(
            crate::TriggerObservationCondition::ControlledCombatDamageSourceSubtype(
                "Ninja".to_owned()
            )
        )
    );
    let reveal = program
        .operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::Reveal,
                    ..
                }
            )
        })
        .unwrap();
    let Operation::ProposeEvent { inputs, .. } = &program.operations[reveal] else {
        unreachable!()
    };
    let revealed = inputs[0];
    let value = program.operations.iter().position(|operation| {
        matches!(operation, Operation::AggregateObjects {
            objects, measure: vizier_rules::ObjectMeasure::Number(vizier_rules::ObjectNumber::ManaValue), ..
        } if *objects == revealed)
    }).unwrap();
    let moved = program
        .operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ProposeEventWithResult {
                    kind: ProposalKind::ZoneMove,
                    ..
                }
            )
        })
        .unwrap();
    assert!(reveal < value && value < moved, "{revealed:?}: {program:?}");
    assert!(has_life_change(&program.operations), "{program:?}");
}

#[test]
fn ninja_damage_filter_requires_the_ability_controllers_objects() {
    let filter = |players| -> ir::ObjectFilter {
        serde_json::from_value(serde_json::json!({"kind":"AllOf","args":[
            {"kind":"Subtype","args":"Ninja"},
            {"kind":"ControlledBy","args":players}
        ]}))
        .unwrap()
    };
    let controlled = filter(serde_json::json!({"kind":"One","args":{"kind":"AbilityController"}}));
    let any_player = filter(serde_json::json!({"kind":"All"}));
    assert_eq!(
        super::vocabulary::controlled_creature_subtype(&controlled),
        Some("Ninja")
    );
    assert_eq!(
        super::vocabulary::controlled_creature_subtype(&any_player),
        None
    );
}

#[test]
fn a_looked_at_card_is_offered_and_then_moved() {
    for text in [
        "When this creature enters, look at the top card of your library. If it's a land card, you may put it onto the battlefield tapped. If you don't put the card onto the battlefield, put it into your hand.",
        "When this creature enters, look at the top card of your library. If it's a Zombie card, you may reveal it and put it into your hand. If you don't put the card into your hand, you may put it into your graveyard.",
        "{3}: Look at the top card of your library. If it's a creature or planeswalker card, you may reveal it and put it into your hand. If you don't put the card into your hand, put it on the bottom of your library.",
    ] {
        let program = program("Creature — Elemental", text);
        assert!(choice_prefix::staged_sequence(&program), "{text}");
    }
}

#[test]
fn an_offer_to_bottom_the_card_of_another_library_waits_once() {
    let program = program(
        "Sorcery",
        "Look at the top card of target player's library. You may put that card on the bottom of that player's library.",
    );
    assert!(choice_prefix::staged_sequence(&program));
    assert_eq!(
        choice_prefix::waiting_positions(&program).map(|waits| waits.len()),
        Some(1)
    );
}

/// The viewer operand of each move to a face-down place, with whether an
/// `if` encloses the move.
fn face_down_viewers(operations: &[Operation], offered: bool, found: &mut Vec<(Register, bool)>) {
    for operation in operations {
        if let Operation::ProposeEventWithResult {
            kind: ProposalKind::ZoneMove,
            inputs,
            ..
        } = operation
        {
            found.extend(inputs.get(5).map(|viewer| (*viewer, offered)));
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            face_down_viewers(then_operations, true, found);
            face_down_viewers(else_operations, true, found);
        } else if let Operation::Simultaneous { operations, .. }
        | Operation::ForEach { operations, .. } = operation
        {
            face_down_viewers(operations, offered, found);
        }
    }
}

fn holds_true(operations: &[Operation], register: Register) -> bool {
    operations.iter().any(|operation| {
        if let Operation::ConstBool { out, value } = operation {
            *out == register && *value
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            holds_true(then_operations, register) || holds_true(else_operations, register)
        } else {
            false
        }
    })
}

#[test]
fn a_looked_at_card_can_be_exiled_face_down() {
    let program = program(
        "Artifact",
        "{T}: Look at the top card of your library. You may exile it face down.",
    );
    let mut moves = Vec::new();
    face_down_viewers(&program.operations, false, &mut moves);
    // The move is offered, and the player who looked keeps what they know
    // (rule 406.3).
    let [(viewer, true)] = moves.as_slice() else {
        panic!("{program:?}");
    };
    assert_ne!(viewer.value_type, ValueType::Player, "{program:?}");
    assert!(holds_true(&program.operations, *viewer), "{program:?}");
    // Only the face-down move takes this card.
    let audits = audit(
        "Artifact",
        "{T}: Look at the top card of your library. You may exile it.",
    );
    assert!(
        audits.iter().any(|audit| !audit.refusals.is_empty()),
        "{audits:?}"
    );
}

fn top(zone: ir::EventZone, count: i64, from: ir::SequenceEnd) -> ir::ObjectSet {
    ir::ObjectSet::Take {
        objects: Box::new(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                zone,
            },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        }),
        count: ir::Expr::Constant(count),
        from,
    }
}

fn library(position: ir::LibraryPosition) -> ir::MovementDestination {
    ir::MovementDestination::Library {
        position,
        order: ir::MovementOrder::DestinationDefault,
        arrival: ir::CardArrival {
            counters: Vec::new(),
            states: Vec::new(),
        },
    }
}

#[test]
fn only_one_top_library_card_to_a_plain_destination_is_read() {
    let card = top(ir::EventZone::Library, 1, ir::SequenceEnd::Top);
    let bottom = library(ir::LibraryPosition::Bottom);
    assert!(matches!(
        library_top::moved(
            &mut Lowering::default(),
            &mut Scope::default(),
            &card,
            &bottom
        ),
        Some(Ok(Objects::Set(_, 1)))
    ));
    for (objects, destination) in [
        (
            top(ir::EventZone::Library, 2, ir::SequenceEnd::Top),
            bottom.clone(),
        ),
        (
            top(ir::EventZone::Library, 1, ir::SequenceEnd::Bottom),
            bottom.clone(),
        ),
        (
            top(ir::EventZone::Graveyard, 1, ir::SequenceEnd::Top),
            bottom.clone(),
        ),
        (card.clone(), library(ir::LibraryPosition::Shuffled)),
        (card.clone(), library(ir::LibraryPosition::BottomRandom)),
    ] {
        assert!(
            library_top::moved(
                &mut Lowering::default(),
                &mut Scope::default(),
                &objects,
                &destination
            )
            .is_none()
        );
    }
}

#[test]
fn a_read_after_a_possible_library_change_refuses() {
    let card = top(ir::EventZone::Library, 1, ir::SequenceEnd::Top);
    let bottom = library(ir::LibraryPosition::Bottom);
    let refused = |scope: &mut Scope| {
        matches!(
            library_top::moved(&mut Lowering::default(), scope, &card, &bottom),
            Some(Err(_))
        )
    };
    // The cursor of a resolution commits each instruction. No cursor commits
    // the parts of a cost (rule 601.2h).
    for paying_cost in [false, true] {
        let mut scope = Scope {
            extent: Extent::Step,
            paying_cost,
            ..Scope::default()
        };
        assert_eq!(refused(&mut scope), paying_cost);
    }
    for (kind, paying_cost, stops) in [
        (ActionKind::InspectLibraryTop, false, false),
        (ActionKind::ShuffleLibrary, false, false),
        (ActionKind::InspectLibraryTop, true, false),
        (ActionKind::ShuffleLibrary, true, true),
    ] {
        let mut scope = Scope {
            paying_cost,
            ..Scope::default()
        };
        let player = scope.controller();
        scope.emitter.push(Operation::ApplyAction {
            kind,
            inputs: vec![player],
            continuation_slot: None,
            item_bound: 1,
        });
        assert_eq!(refused(&mut scope), stops, "{kind:?} {paying_cost}");
    }
}

fn shuffles(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::ShuffleLibrary,
            ..
        }
    )
}

#[test]
fn the_controller_shuffles_once_after_the_targets_move() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Shuffle any number of target creature cards from your graveyard into your library.",
        ),
        (
            "Artifact",
            "{2}: Shuffle up to five target cards from your graveyard into your library.",
        ),
    ] {
        let program = program(type_line, text);
        let operations = program.operations.as_slice();
        let moved = operations
            .iter()
            .position(|operation| matches!(operation, Operation::Simultaneous { .. }));
        let shuffled = operations.iter().position(shuffles);
        assert!(moved.is_some() && moved < shuffled, "{operations:?}");
        assert_eq!(
            operations
                .iter()
                .filter(|operation| shuffles(operation))
                .count(),
            1,
            "{text}"
        );
    }
}

#[test]
fn cards_of_any_graveyard_shuffle_only_their_owners() {
    let program = program(
        "Instant",
        "Choose up to three target cards in graveyards. The owners of those cards shuffle them into their libraries. You gain 2 life.",
    );
    let operations = program.operations.as_slice();
    assert!(!operations.iter().any(shuffles), "{operations:?}");
    assert!(
        operations.iter().any(|operation| matches!(operation,
            Operation::ForEach { operations, .. }
            if operations.iter().any(|inner| matches!(inner,
                Operation::If { then_operations, else_operations, .. }
                if else_operations.is_empty()
                    && then_operations.iter().any(shuffles))))),
        "{operations:?}"
    );
}

/// Rules 401.4 and 701.24a: the owners of the two moved creatures each
/// shuffle after the move. One owner of both shuffles once.
#[test]
fn a_group_shuffled_in_by_those_players_is_shuffled_by_each_owner() {
    let program = program(
        "Creature \u{2014} Elemental",
        "{2}{U}, {T}: Put this creature and target creature on top of their owners' libraries, then those players shuffle their libraries.",
    );
    let operations = program.operations.as_slice();
    let owners = operations.iter().find_map(|operation| {
        if let Operation::Select {
            out,
            selector: vizier_rules::SelectorKind::OwnersOfObjects,
            ..
        } = operation
        {
            Some(*out)
        } else {
            None
        }
    });
    let moved = operations
        .iter()
        .position(|operation| matches!(operation, Operation::Simultaneous { .. }));
    let shuffled = operations.iter().position(|operation| {
        matches!(operation, Operation::ForEach { collection, operations, .. }
            if owners == Some(*collection) && operations.iter().any(shuffles))
    });
    assert!(moved.is_some() && moved < shuffled, "{operations:?}");
}
