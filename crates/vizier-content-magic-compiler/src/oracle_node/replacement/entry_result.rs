//! "As this enters, ...": an instruction that takes or counts something, and
//! the part of the permanent that reads it (rules 614.1c and 614.12). The
//! producer and the reader are read each by itself and joined by the result
//! number, so any reader goes with any producer that gives what it reads.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::{
    CounterKind, DevourQuality, EntryExiledCards, EntryProducer, EntryReader,
};
use vizier_rules::Program;

use super::super::vocabulary;
use super::entry_selection;

/// What one instruction, or a choice and its move, gives.
struct Produced {
    producer: EntryProducer,
    /// The result that names it.
    result: u32,
    /// The cards of an exile are one, or any number.
    one: bool,
    /// The instructions that made it.
    instructions: usize,
}

pub(super) fn program(body: &ir::Program) -> Option<Program> {
    let produced = producer(&body.instructions)?;
    let reader = reader(&body.instructions[produced.instructions..], &produced)?;
    joined(&produced, reader)
}

/// The program of a producer and a reader. A sacrifice for counters and a
/// bare exile are the devour and linked exile programs.
fn joined(produced: &Produced, reader: Option<EntryReader>) -> Option<Program> {
    match (produced.producer, reader) {
        (EntryProducer::Sacrificed(quality), Some(EntryReader::Counters { each }))
            if quality != DevourQuality::UntappedForest =>
        {
            Some(if quality == DevourQuality::Creature {
                crate::compiler_devour::program(each)
            } else {
                crate::compiler_devour::named_program(each, quality)
            })
        }
        (
            EntryProducer::Exiled {
                cards,
                up_to_announced: false,
            },
            None,
        ) => Some(crate::compiler_devour::exile_program(cards, produced.one)),
        // A later ability reads the number of a sacrifice (rule 607.2a). A
        // Forest sacrifice has such a reader; no other sacrifice is taken
        // without one.
        (EntryProducer::Sacrificed(DevourQuality::UntappedForest), None) => Some(
            crate::compiler_devour::reading_program(produced.producer, EntryReader::Record),
        ),
        (producer, Some(reader)) if !produced.one && producer.supplies(reader) => {
            Some(crate::compiler_devour::reading_program(producer, reader))
        }
        (_, _) => None,
    }
}

fn producer(instructions: &[ir::Instruction]) -> Option<Produced> {
    let [ir::Instruction::Effect { operation, result }, rest @ ..] = instructions else {
        return None;
    };
    let produced = |producer, instructions| Produced {
        producer,
        result: result.0,
        one: false,
        instructions,
    };
    if let ir::Operation::RemoveCounters { removals } = operation {
        let [removal] = removals.as_slice() else {
            return None;
        };
        return removes_every_counter(removal)
            .then(|| produced(EntryProducer::CountersRemovedFromAll, 1));
    }
    if let ir::Operation::Keyword {
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        action:
            ir::KeywordAction::RollDie {
                sides,
                times: Some(ir::Expr::CastX(ir::ObjectRef::Source)),
            },
    } = operation
        && *sides > 0
    {
        return Some(produced(EntryProducer::DiceTotal { sides: *sides }, 1));
    }
    if let ir::Operation::Sacrifice {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        objects:
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter,
            },
        choose: Some(ir::Count::AnyNumber),
    } = operation
    {
        let quality = entry_selection::sacrificed(filter)?;
        return Some(produced(EntryProducer::Sacrificed(quality), 1));
    }
    exiled(operation, result.0, rest.first()?)
}

/// A choice of cards of the graveyard and their move to exile.
fn exiled(first: &ir::Operation, chosen: u32, second: &ir::Instruction) -> Option<Produced> {
    let ir::Operation::ChooseObjects {
        player: ir::PlayerRef::AbilityController,
        objects,
        count,
        constraints,
    } = first
    else {
        return None;
    };
    let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::Move {
                objects: ir::ObjectSet::Selected(selection),
                destination:
                    ir::MovementDestination::Exile {
                        arrival,
                        visibility: ir::ExileVisibility::FaceUp,
                    },
                qualifiers,
            },
    } = second
    else {
        return None;
    };
    if selection.0 != chosen
        || !constraints.is_empty()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !qualifiers.is_empty()
    {
        return None;
    }
    let (one, up_to_announced) = match count {
        ir::Count::AnyNumber => (false, false),
        ir::Count::Exactly(ir::Expr::Constant(1))
        | ir::Count::AsManyAsCan(ir::Expr::Constant(1)) => (true, false),
        ir::Count::UpTo(ir::Expr::CastX(ir::ObjectRef::Source)) => (false, true),
        ir::Count::Exactly(_)
        | ir::Count::UpTo(_)
        | ir::Count::AtLeast(_)
        | ir::Count::AsManyAsCan(_)
        | ir::Count::PerPlayer { .. }
        | ir::Count::Between { .. }
        | ir::Count::All => return None,
    };
    Some(Produced {
        producer: EntryProducer::Exiled {
            cards: graveyard_cards(objects)?,
            up_to_announced,
        },
        result: result.0,
        one,
        instructions: 2,
    })
}

/// The kind of cards of the controller's graveyard that the set names.
fn graveyard_cards(objects: &ir::ObjectSet) -> Option<EntryExiledCards> {
    let own_graveyard = |scope: &ir::ZoneScope| {
        matches!(
            scope,
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                zone: ir::EventZone::Graveyard,
            }
        )
    };
    if let ir::ObjectSet::Zone {
        scope,
        kind: ir::ObjectKind::Card,
        filter,
    } = objects
        && own_graveyard(scope)
    {
        return entry_selection::exiled(filter);
    }
    let ir::ObjectSet::AnyZone(ir::ObjectFilter::AllOf(parts)) = objects else {
        return None;
    };
    let [kind, ir::ObjectFilter::InZone(scope)] = parts.as_slice() else {
        return None;
    };
    own_graveyard(scope)
        .then(|| entry_selection::exiled(kind))
        .flatten()
}

/// How the instructions that follow read the result. `Some(None)` is no
/// reader.
fn reader(rest: &[ir::Instruction], produced: &Produced) -> Option<Option<EntryReader>> {
    let change = match rest {
        [] => return Some(None),
        [
            ir::Instruction::Effect {
                operation: ir::Operation::ModifyEvent { change },
                ..
            },
        ] => change,
        [..] => return None,
    };
    if let ir::EventChange::AddCounters { kind, amount } = change
        && vocabulary::resolved_counter(kind) == Some(CounterKind::PlusOnePlusOne)
    {
        return counted(amount, produced).map(|each| Some(EntryReader::Counters { each }));
    }
    if let ir::EventChange::Entry(ir::BattlefieldState::Changes(changes)) = change
        && total_power_toughness(changes, produced)
    {
        return Some(Some(EntryReader::TotalPowerToughness));
    }
    None
}

/// How many counters the amount gives for each unit of the result.
fn counted(amount: &ir::Expr, produced: &Produced) -> Option<u32> {
    if let ir::Expr::Multiply(each, number) = amount
        && let ir::Expr::Constant(each) = each.as_ref()
    {
        return (counted(number, produced) == Some(1))
            .then(|| u32::try_from(*each).ok())
            .flatten()
            .filter(|each| *each > 0);
    }
    let reads = match produced.producer {
        EntryProducer::CountersRemovedFromAll => {
            matches!(amount, ir::Expr::CountersRemoved(of) if of.0 == produced.result)
        }
        EntryProducer::DiceTotal { .. } => {
            matches!(amount, ir::Expr::Dice(ir::DiceMeasure::Total))
        }
        EntryProducer::Sacrificed(_) | EntryProducer::Exiled { .. } => {
            matches!(amount, ir::Expr::CountObjects(set) if names_the_objects(set, produced))
        }
    };
    reads.then_some(1)
}

/// Whether the set is every object that the producer took.
fn names_the_objects(set: &ir::ObjectSet, produced: &Produced) -> bool {
    if let ir::ObjectSet::Transition { result, phase } = set {
        // A sacrificed permanent is read as it last was on the battlefield
        // (rule 608.2h), an exiled card as it is in exile.
        let read = match phase {
            ir::ObjectPhase::Before => matches!(produced.producer, EntryProducer::Sacrificed(_)),
            ir::ObjectPhase::After => matches!(produced.producer, EntryProducer::Exiled { .. }),
        };
        return read && result.0 == produced.result;
    }
    matches!(
        set,
        ir::ObjectSet::Matching { objects, filter }
            if names_the_objects(objects, produced) && every_object_passes(filter, produced)
    )
}

/// A filter that each exiled card passes: its kind, in exile.
fn every_object_passes(filter: &ir::ObjectFilter, produced: &Produced) -> bool {
    let EntryProducer::Exiled {
        cards: EntryExiledCards::Creature,
        ..
    } = produced.producer
    else {
        return false;
    };
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return false;
    };
    matches!(
        parts.as_slice(),
        [
            ir::ObjectFilter::CardType(CardType::Creature),
            ir::ObjectFilter::InZone(ir::ZoneScope::Shared(ir::EventZone::Exile)),
        ]
    )
}

/// "Its power becomes the total power of those creatures and its toughness
/// becomes their total toughness."
fn total_power_toughness(changes: &[ir::Change], produced: &Produced) -> bool {
    let total = |value: &ir::Expr, wanted: ir::Property| {
        matches!(
            value,
            ir::Expr::Aggregate {
                objects,
                property,
                aggregation: ir::Aggregation::Sum,
            } if std::mem::discriminant(property) == std::mem::discriminant(&wanted)
                && names_the_objects(objects, produced)
        )
    };
    matches!(
        changes,
        [
            ir::Change::SetBasePowerToughness {
                power: Some(power),
                toughness: None,
            },
            ir::Change::SetBasePowerToughness {
                power: None,
                toughness: Some(toughness),
            },
        ] if total(power, ir::Property::Power) && total(toughness, ir::Property::Toughness)
    )
}

/// Every counter of every permanent, with no choice.
fn removes_every_counter(removal: &ir::CounterRemoval) -> bool {
    let ir::CounterRemoval {
        player: _,
        recipients,
        kind,
        amount,
        selection,
    } = removal;
    kind.is_none()
        && selection.is_none()
        && matches!(amount, ir::CounterAmount::All)
        && matches!(
            recipients,
            ir::Recipients::Objects(ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: ir::ObjectFilter::Any,
            })
        )
}
