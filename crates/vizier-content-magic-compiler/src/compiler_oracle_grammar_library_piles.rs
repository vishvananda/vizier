//! Bind the public two-pile hand/graveyard sequence to its exact results.
use oracle_ir::ir::{
    self, EventZone, Instruction::Effect, MovementDestination, ObjectPhase, ObjectSet, Operation,
    PlayerRef, PlayerSet, ResultId,
};

pub(super) fn spell(announcement: &ir::Announcement, body: &ir::Program) -> Option<super::Lowered> {
    let (count, opponent_separates) = operands(announcement, body)?;
    Some(crate::compiler_public_library_piles::ability(
        count,
        opponent_separates,
        false,
    ))
}

pub(super) fn entry(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<super::Lowered> {
    super::is_source_entry(event).then_some(())?;
    let (count, opponent_separates) = operands(announcement, body)?;
    Some(crate::compiler_public_library_piles::ability(
        count,
        opponent_separates,
        true,
    ))
}

fn operands(announcement: &ir::Announcement, body: &ir::Program) -> Option<(u16, bool)> {
    super::unannounced(announcement).then_some(())?;
    let [
        Effect {
            result: reveal,
            operation: Operation::Reveal { objects: top },
        },
        Effect {
            result: piles,
            operation:
                Operation::SeparatePiles {
                    objects,
                    separator,
                    chooser,
                    visibility: None,
                },
        },
        Effect {
            result: hand,
            operation:
                Operation::Move {
                    objects: ObjectSet::Selected(selected),
                    destination: MovementDestination::OwnersHand(hand_arrival),
                    qualifiers: hand_qualifiers,
                },
        },
        Effect {
            operation:
                Operation::Move {
                    objects: remaining,
                    destination: MovementDestination::OwnersGraveyard(graveyard_arrival),
                    qualifiers: graveyard_qualifiers,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !observed_library_window(objects, reveal)
        || !remainder(remaining, reveal, hand)
        || selected.0 != piles.0
        || !hand_qualifiers.is_empty()
        || !graveyard_qualifiers.is_empty()
        || !hand_arrival.counters.is_empty()
        || !hand_arrival.states.is_empty()
        || !graveyard_arrival.counters.is_empty()
        || !graveyard_arrival.states.is_empty()
    {
        return None;
    }
    let count = u16::try_from(super::library_inspection::controller_top_count(top)?).ok()?;
    if !(1..=vizier_rules::library_pile_action::MAX_CARDS).contains(&count) {
        return None;
    }
    match (separator, chooser) {
        (separator, PlayerRef::AbilityController) if opponent(separator) => Some((count, true)),
        (PlayerRef::AbilityController, chooser) if opponent(chooser) => Some((count, false)),
        _ => None,
    }
}

fn opponent(player: &PlayerRef) -> bool {
    matches!(player, PlayerRef::OneOf(players)
        if matches!(players.as_ref(), PlayerSet::OpponentsOf(PlayerRef::AbilityController)))
}

fn observed_library_window(objects: &ObjectSet, reveal: &ResultId) -> bool {
    matches!(objects, ObjectSet::InZone { zone: EventZone::Library, objects }
        if matches!(objects.as_ref(), ObjectSet::Observed(result) if result.0 == reveal.0))
}

fn remainder(objects: &ObjectSet, reveal: &ResultId, hand: &ResultId) -> bool {
    let ObjectSet::InZone {
        zone: EventZone::Library,
        objects,
    } = objects
    else {
        return false;
    };
    let ObjectSet::Difference { objects, excluding } = objects.as_ref() else {
        return false;
    };
    let exclusion = match excluding.as_ref() {
        ObjectSet::Union(parts) if let [part] = parts.as_slice() => part,
        exclusion => exclusion,
    };
    matches!(objects.as_ref(), ObjectSet::Observed(result) if result.0 == reveal.0)
        && matches!(exclusion, ObjectSet::Transition { result, phase: ObjectPhase::Before }
            if result.0 == hand.0)
}
