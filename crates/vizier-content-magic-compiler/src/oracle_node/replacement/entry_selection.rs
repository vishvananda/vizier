//! "As this enters, sacrifice ..." and "As this enters, exile ... from your
//! graveyard" (CR 614.1c). The controller chooses as the permanent enters, and
//! the chosen objects move before it does.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::{CounterKind, DevourQuality, EntryExiledCards};
use vizier_rules::Program;

use super::vocabulary;

/// The two instructions that name a choice and what becomes of it.
pub(super) fn program(body: &ir::Program) -> Option<Program> {
    let [
        ir::Instruction::Effect {
            operation: first,
            result,
        },
        ir::Instruction::Effect {
            operation: second, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    sacrifice_for_counters(first, result.0, second).or_else(|| exile(first, result.0, second))
}

/// "Sacrifice any number of permanents. It enters with that many +1/+1
/// counters on it." The permanent counts what it took, as devour does (CR
/// 702.82a).
fn sacrifice_for_counters(
    first: &ir::Operation,
    result: u32,
    second: &ir::Operation,
) -> Option<Program> {
    let ir::Operation::Sacrifice {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        objects:
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter,
            },
        choose: Some(ir::Count::AnyNumber),
    } = first
    else {
        return None;
    };
    let ir::Operation::ModifyEvent {
        change: ir::EventChange::AddCounters { kind, amount },
    } = second
    else {
        return None;
    };
    if vocabulary::resolved_counter(kind) != Some(CounterKind::PlusOnePlusOne) {
        return None;
    }
    let multiplier = taken(amount, result)?;
    let quality = sacrificed(filter)?;
    Some(if quality == DevourQuality::Creature {
        crate::compiler_devour::program(multiplier)
    } else {
        crate::compiler_devour::named_program(multiplier, quality)
    })
}

/// How many counters the amount gives for each object that the instruction
/// `result` moved.
fn taken(amount: &ir::Expr, result: u32) -> Option<u32> {
    if let ir::Expr::Multiply(each, number) = amount
        && let ir::Expr::Constant(each) = each.as_ref()
        && taken(number, result) == Some(1)
    {
        return u32::try_from(*each).ok();
    }
    if let ir::Expr::CountObjects(set) = amount
        && let ir::ObjectSet::Transition {
            result: of,
            phase: ir::ObjectPhase::Before,
        } = set.as_ref()
        && of.0 == result
    {
        return Some(1);
    }
    None
}

fn sacrificed(filter: &ir::ObjectFilter) -> Option<DevourQuality> {
    if matches!(filter, ir::ObjectFilter::Any) {
        return Some(DevourQuality::Permanent);
    }
    if matches!(filter, ir::ObjectFilter::CardType(CardType::Creature)) {
        return Some(DevourQuality::Creature);
    }
    if let ir::ObjectFilter::AnyOf(parts) = filter
        && let [
            ir::ObjectFilter::CardType(CardType::Creature),
            ir::ObjectFilter::CardType(CardType::Planeswalker),
        ] = parts.as_slice()
    {
        return Some(DevourQuality::CreatureOrPlaneswalker);
    }
    None
}

/// "Exile a creature card from your graveyard" and "exile any number of
/// creature cards from your graveyard". The cards are linked to the permanent
/// (CR 607.2a).
fn exile(first: &ir::Operation, result: u32, second: &ir::Operation) -> Option<Program> {
    let ir::Operation::ChooseObjects {
        player: ir::PlayerRef::AbilityController,
        objects:
            ir::ObjectSet::Zone {
                scope:
                    ir::ZoneScope::Players {
                        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                        zone: ir::EventZone::Graveyard,
                    },
                kind: ir::ObjectKind::Card,
                filter,
            },
        count,
        constraints,
    } = first
    else {
        return None;
    };
    let ir::Operation::Move {
        objects: ir::ObjectSet::Selected(selection),
        destination:
            ir::MovementDestination::Exile {
                arrival,
                visibility: ir::ExileVisibility::FaceUp,
            },
        qualifiers,
    } = second
    else {
        return None;
    };
    if selection.0 != result
        || !constraints.is_empty()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !qualifiers.is_empty()
    {
        return None;
    }
    let one = match count {
        ir::Count::AnyNumber => false,
        ir::Count::Exactly(ir::Expr::Constant(1))
        | ir::Count::AsManyAsCan(ir::Expr::Constant(1)) => true,
        ir::Count::Exactly(_)
        | ir::Count::UpTo(_)
        | ir::Count::AtLeast(_)
        | ir::Count::AsManyAsCan(_)
        | ir::Count::PerPlayer { .. }
        | ir::Count::Between { .. }
        | ir::Count::All => return None,
    };
    Some(crate::compiler_devour::exile_program(exiled(filter)?, one))
}

fn exiled(filter: &ir::ObjectFilter) -> Option<EntryExiledCards> {
    if matches!(filter, ir::ObjectFilter::CardType(CardType::Creature)) {
        return Some(EntryExiledCards::Creature);
    }
    if let ir::ObjectFilter::AnyOf(parts) = filter
        && let [
            ir::ObjectFilter::CardType(CardType::Instant),
            ir::ObjectFilter::CardType(CardType::Sorcery),
        ] = parts.as_slice()
    {
        return Some(EntryExiledCards::InstantOrSorcery);
    }
    None
}
