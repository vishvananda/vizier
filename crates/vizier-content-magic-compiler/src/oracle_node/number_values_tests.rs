//! Numbers that the engine holds and an instruction reads: of one object, of a
//! set, of this turn and of an earlier instruction.

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    CounterKind, ObjectMeasure, ObjectNumber, Operation, ProgramKind, ProposalKind, QueryKind,
};

use super::bindings::{Resolution, Scope};
use super::context::Lowering;
use super::tests::audit;
use super::{NodeAbility, values};

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

/// The operations of the first ability of an accepted spell or trigger, the
/// nested blocks after the block that holds them.
fn operations(type_line: &str, text: &str) -> Vec<Operation> {
    assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    let program = match audit(type_line, text)
        .into_iter()
        .find_map(|row| row.lowered)
    {
        Some(NodeAbility::Spell(body)) => body.program,
        Some(NodeAbility::Triggered(triggered)) => triggered.body.program,
        other => panic!("{text}: {other:?}"),
    };
    program.operations
}

fn refused_for(type_line: &str, text: &str, reason: &str) {
    let found = refusals(type_line, text);
    assert!(
        found.iter().any(|refusal| refusal.contains(reason)),
        "{text}: {found:?}"
    );
}

fn position(operations: &[Operation], found: impl Fn(&Operation) -> bool) -> usize {
    operations
        .iter()
        .position(found)
        .unwrap_or_else(|| panic!("{operations:?}"))
}

#[test]
fn counters_among_permanents_are_one_sum() {
    let operations = operations(
        "Sorcery",
        "Draw a card for each time counter among permanents you control.",
    );
    position(&operations, |operation| {
        matches!(
            operation,
            Operation::AggregateObjects {
                measure: ObjectMeasure::Counters(Some(CounterKind::Time)),
                ..
            }
        )
    });
}

#[test]
fn every_counter_of_a_target_is_read_before_it_leaves() {
    let operations = operations(
        "Instant",
        "Exile target creature. You gain life equal to the number of counters on it.",
    );
    let read = position(&operations, |operation| {
        matches!(
            operation,
            Operation::Query {
                kind: QueryKind::ObjectReferenceCounterCount,
                ..
            }
        )
    });
    let moved = position(&operations, |operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                ..
            } | Operation::ProposeEventWithResult {
                kind: ProposalKind::ZoneMove,
                ..
            }
        )
    });
    assert!(read < moved, "{operations:?}");
}

#[test]
fn a_count_after_a_placement_reads_the_committed_counters() {
    let operations = operations(
        "Sorcery",
        "Put a +1/+1 counter on target creature. You gain life equal to the number of +1/+1 counters on that creature.",
    );
    let placed = position(&operations, |operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                ..
            }
        )
    });
    let read = position(&operations, |operation| {
        matches!(
            operation,
            Operation::Query {
                kind: QueryKind::ObjectCounterCount,
                ..
            }
        )
    });
    assert!(placed < read, "{operations:?}");
}

#[test]
fn counters_of_each_affected_object_are_refused() {
    refused_for(
        "Creature",
        "Each Fungus creature gets +1/+1 for each spore counter on it.",
        "counter count of each affected object",
    );
}

#[test]
fn the_sacrificed_creature_is_read_as_it_last_existed() {
    let operations = operations(
        "Instant",
        "Target player sacrifices a creature of their choice, then gains life equal to that creature's toughness.",
    );
    let loaded = position(&operations, |operation| {
        matches!(
            operation,
            Operation::LoadCapture {
                capture_tag: vizier_rules::SACRIFICED_OBJECTS_CAPTURE,
                ..
            }
        )
    });
    let read = position(&operations, |operation| {
        matches!(
            operation,
            Operation::AggregateObjects {
                measure: ObjectMeasure::Number(ObjectNumber::Toughness),
                maximum: 1,
                ..
            }
        )
    });
    assert!(loaded < read, "{operations:?}");
}

fn player_number(number: ir::PlayerNumber) -> Option<Vec<Operation>> {
    let expr = ir::Expr::PlayerNumber {
        player: ir::PlayerRef::AbilityController,
        number,
    };
    let mut scope = Scope::default();
    values::lower_int(&mut Lowering::default(), &mut scope, &expr)
        .ok()
        .map(|_| scope.emitter.finish(ProgramKind::Resolution).operations)
}

#[test]
fn a_player_number_is_one_query_or_fact() {
    for (number, expected) in [
        (ir::PlayerNumber::CardsInHand, QueryKind::PlayerHandSize),
        (
            ir::PlayerNumber::CardsDrawnThisTurn,
            QueryKind::PlayerCardsDrawnThisTurn,
        ),
        (
            ir::PlayerNumber::CardsCycledOrDiscardedThisTurn,
            QueryKind::PlayerFact,
        ),
        (ir::PlayerNumber::Energy, QueryKind::ObjectCounterCount),
        (ir::PlayerNumber::TurnsBegun, QueryKind::PlayerFact),
    ] {
        let operations = player_number(number).expect("lowers");
        position(
            &operations,
            |operation| matches!(operation, Operation::Query { kind, .. } if *kind == expected),
        );
    }
    for number in [
        ir::PlayerNumber::UnspentMana,
        ir::PlayerNumber::StartingDeckSize,
    ] {
        assert_eq!(player_number(number), None);
    }
}

#[test]
fn a_resolving_spell_reads_how_often_it_was_kicked() {
    let expr = ir::Expr::TimesKicked(ir::ObjectRef::Source);
    let lower = |resolution| {
        let mut scope = Scope {
            resolution,
            ..Scope::default()
        };
        values::lower_int(&mut Lowering::default(), &mut scope, &expr)
            .ok()
            .map(|_| scope.emitter.finish(ProgramKind::Resolution).operations)
    };
    let operations = lower(Resolution::Spell).expect("lowers");
    position(&operations, |operation| {
        matches!(
            operation,
            Operation::Query {
                kind: QueryKind::SpellTimesKicked,
                ..
            }
        )
    });
    // A permanent would need its casting facts (rule 400.7d).
    assert_eq!(lower(Resolution::Triggered), None);
}
