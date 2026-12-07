//! A named-card choice followed by one ordered library consultation.

use oracle_ir_grammar::model::ir::{
    Announcement, CardArrival, EventZone, ExileArrival, ExileVisibility, Expr, Instruction,
    MovementDestination, ObjectFilter, ObjectKind, ObjectSet, Operand, Operation, PlayerRef,
    PlayerSet, Program, ResultId, SequenceEnd, ValueKind, ZoneScope,
};

use super::super::{Lowered, unannounced};

pub(super) fn lower(announcement: &Announcement, body: &Program) -> Option<Lowered> {
    if !unannounced(announcement) {
        return None;
    }
    let [
        Instruction::Effect {
            operation: choose, ..
        },
        Instruction::Effect {
            operation: initial, ..
        },
        Instruction::Effect {
            operation: reveal,
            result,
        },
        Instruction::Effect {
            operation: collect, ..
        },
        Instruction::Effect {
            operation: remainder,
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !names_card(choose)
        || !matches!(
            reveal,
            Operation::RevealUntil {
                library: PlayerRef::AbilityController,
                filter: ObjectFilter::Chosen(ValueKind::CardName),
                count: Expr::Constant(1),
                at_most: None,
            }
        )
        || !collects_named(collect, result)
        || !exiles_other_observations(remainder, result)
    {
        return None;
    }
    Some(crate::compiler_library_search::consultation(initial_count(
        initial,
    )?))
}

fn names_card(operation: &Operation) -> bool {
    let Operation::ChooseValue {
        choosers: PlayerSet::One(PlayerRef::AbilityController),
        kind: ValueKind::CardName,
        terms,
    } = operation
    else {
        return false;
    };
    terms.ordinary_count() == Some(1)
        && matches!(terms.options.as_slice(), [Operand::Term { family, form, operands }]
            if family == "CardsInOracle" && form == "AnyOracleCard" && operands.is_empty())
}

fn initial_count(operation: &Operation) -> Option<u32> {
    let ObjectSet::Take {
        objects,
        count: Expr::Constant(count),
        from: SequenceEnd::Top,
    } = default_exile(operation)?
    else {
        return None;
    };
    if !matches!(
        objects.as_ref(),
        ObjectSet::Zone {
            scope: ZoneScope::Players {
                zone: EventZone::Library,
                players: PlayerSet::One(PlayerRef::AbilityController),
            },
            kind: ObjectKind::Card,
            filter: ObjectFilter::Any,
        }
    ) {
        return None;
    }
    u32::try_from(*count).ok()
}

fn collects_named(operation: &Operation, result: &ResultId) -> bool {
    matches!(operation, Operation::Move {
        objects,
        destination: MovementDestination::OwnersHand(CardArrival { counters, states }),
        qualifiers,
    } if counters.is_empty() && states.is_empty() && qualifiers.is_empty()
         && named_observation(objects, result))
}

fn exiles_other_observations(operation: &Operation, result: &ResultId) -> bool {
    let Some(ObjectSet::InZone {
        objects,
        zone: EventZone::Library,
    }) = default_exile(operation)
    else {
        return false;
    };
    matches!(objects.as_ref(), ObjectSet::Difference { objects, excluding }
        if observed(objects, result) && named_observation(excluding, result))
}

fn named_observation(objects: &ObjectSet, result: &ResultId) -> bool {
    matches!(objects, ObjectSet::Matching {
        objects,
        filter: ObjectFilter::Chosen(ValueKind::CardName),
    } if observed(objects, result))
}

fn observed(objects: &ObjectSet, result: &ResultId) -> bool {
    matches!(objects, ObjectSet::Observed(actual) if actual.0 == result.0)
}

fn default_exile(operation: &Operation) -> Option<&ObjectSet> {
    let Operation::Move {
        objects,
        destination:
            MovementDestination::Exile {
                visibility: ExileVisibility::FaceUp,
                arrival: ExileArrival { counters, states },
            },
        qualifiers,
    } = operation
    else {
        return None;
    };
    (counters.is_empty() && states.is_empty() && qualifiers.is_empty()).then_some(objects)
}
