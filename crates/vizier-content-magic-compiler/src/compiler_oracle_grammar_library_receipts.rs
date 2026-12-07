//! Bind library observations and transitions to the operations that produced them.

use oracle_ir::{counter::CounterKind, ir};
use oracle_ir_grammar::model::mtg_types::CardType;

use super::super::{Lowered, library_inspection, unannounced};
use super::{bounded_count, branches::draw_count};
use ir::{
    EventZone, Expr::Constant, Instruction::Effect, ObjectSet, Operation,
    PlayerRef::AbilityController, PlayerSet::One,
};

pub(super) fn lower(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    unannounced(announcement).then_some(())?;
    revealed_draw_and_cast(&body.instructions)
        .or_else(|| revealed_creature_entry(&body.instructions))
}

fn revealed_draw_and_cast(instructions: &[ir::Instruction]) -> Option<Lowered> {
    let [
        Effect {
            result: draw,
            operation,
        },
        Effect {
            operation: Operation::Reveal { objects: revealed },
            ..
        },
        Effect {
            operation:
                Operation::PlayCards {
                    actor: One(AbilityController),
                    action: ir::CardPlayAction::CastSpell,
                    cards,
                    count: ir::Count::UpTo(Constant(1)),
                    terms,
                    group: None,
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    if !arrived_in(revealed, draw, &EventZone::Hand)
        || !arrived_in(cards, draw, &EventZone::Hand)
        || !free_cast(terms)
    {
        return None;
    }
    Some(crate::compiler_draw_reveal_cast::spell(draw_count(
        operation,
    )?))
}

fn free_cast(terms: &ir::PlayTerms) -> bool {
    matches!(terms, ir::PlayTerms {
        limit: None,
        during: None,
        cost: ir::PlayCost::Free,
        spend_as: None,
        into_exile: false,
        condition: None,
        effects,
        flash: false,
        may_look: false,
        then: None,
        face_down: None,
        cast_filter: None,
    } if effects.is_empty())
}

fn revealed_creature_entry(instructions: &[ir::Instruction]) -> Option<Lowered> {
    use ir::{Change, Duration, EffectEvaluation, EffectSubjects, ObjectFilter, ObjectRef};

    let [
        Effect {
            result: reveal,
            operation: Operation::Reveal { objects: top },
        },
        Effect {
            result: choose,
            operation:
                Operation::ChooseObjects {
                    player: AbilityController,
                    objects:
                        ObjectSet::Matching {
                            objects: available,
                            filter: ObjectFilter::CardType(CardType::Creature),
                        },
                    count: ir::Count::AsManyAsCan(Constant(1)),
                    constraints,
                },
        },
        Effect {
            result: moved,
            operation:
                Operation::Move {
                    objects: ObjectSet::Selected(selected),
                    destination,
                    qualifiers,
                },
        },
        Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: EffectSubjects::Objects(arrivals),
                    changes,
                    duration: Duration::UntilNextTurn(AbilityController),
                    evaluation: EffectEvaluation::Snapshot,
                },
            ..
        },
        Effect {
            operation:
                Operation::Shuffle {
                    players: One(AbilityController),
                    excluding: None,
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    let [
        ir::SelectionConstraint::CanMoveTo {
            destination: allowed,
        },
    ] = constraints.as_slice()
    else {
        return None;
    };
    let counters = entry_counters(destination)?;
    if !matches!(available.as_ref(), ObjectSet::InZone {
        objects, zone: EventZone::Library,
    } if matches!(objects.as_ref(), ObjectSet::Observed(observed) if observed.0 == reveal.0))
        || choose.0 != selected.0
        || !qualifiers.is_empty()
        || entry_counters(allowed)? != counters
        || !matches!(
            changes.as_slice(),
            [Change::GrantKeyword(ir::Keyword::Hexproof)]
        )
        || !arrived_in(arrivals, moved, &EventZone::Battlefield)
    {
        return None;
    }
    let count = bounded_count(library_inspection::controller_top_count(top)?)?;
    Some(crate::compiler_revealed_creature::spell(count, counters))
}

fn entry_counters(destination: &ir::MovementDestination) -> Option<u16> {
    let ir::MovementDestination::Battlefield {
        controller: ir::EntryController::Player(AbilityController),
        arrival:
            ir::BattlefieldArrival {
                controller: None,
                tapped: false,
                counters,
                states,
            },
    } = destination
    else {
        return None;
    };
    let [(CounterKind::PowerToughness(1, 1), Constant(counters))] = counters.as_slice() else {
        return None;
    };
    states.is_empty().then_some(())?;
    bounded_count(*counters)
}

fn arrived_in(objects: &ObjectSet, result: &ir::ResultId, expected: &EventZone) -> bool {
    matches!(objects, ObjectSet::InZone { objects, zone } if zone == expected
        && matches!(objects.as_ref(), ObjectSet::Transition { result: actual, phase: ir::ObjectPhase::After }
            if actual.0 == result.0))
}
