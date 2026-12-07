//! The remaining drawn-card settlement is a typed queue, not evaluator history.
use std::collections::BTreeSet;

use super::{action_choice, cards_drawn_this_turn, hand_candidates, is_ability};
use crate::game::in_flight::{
    InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec, ObjectGroupSelection,
};
use crate::{EngineFault, MagicEngine, ObjectGroupChoiceKind};
use vizier_core::ObjectId;

fn eligible(engine: &MagicEngine, cursor: &InFlightAction, cards: &[ObjectId]) -> Option<u32> {
    let InFlightSubject::ResolutionAbility(object) = cursor.subject else {
        return None;
    };
    let InFlightStage::Payment(choices) = &cursor.stage else {
        return None;
    };
    let action = action_choice(engine.rules_query(), object)?;
    let count = usize::try_from(action.choose_count).ok()?;
    if !is_ability(engine, object)
        || !engine.rules_query().is_resolving_object(object)
        || action.player != cursor.decision_player
        || action.draw_count <= 0
        || choices != &crate::state::StackChoices::default()
        || cards.is_empty()
        || cards.len() > count
        || cards.iter().copied().collect::<BTreeSet<_>>().len() != cards.len()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.spent_floating.is_empty()
        || cursor.mana_ability.is_some()
        || cursor.evaluation.is_some()
        || cursor.boundary_damage.is_some()
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
    {
        return None;
    }
    let hand = hand_candidates(engine.rules_query(), action.player);
    let drawn = cards_drawn_this_turn(engine, action.player);
    if cards
        .iter()
        .any(|card| !hand.contains(card) || !drawn.contains(card))
    {
        return None;
    }
    u32::try_from(action.life_cost)
        .ok()
        .filter(|cost| *cost > 0)
}

pub(in crate::game) fn payment_queue<'a>(
    engine: &MagicEngine,
    cursor: &'a InFlightAction,
) -> Option<&'a [ObjectId]> {
    let [selection] = cursor.object_group_selections.as_slice() else {
        return None;
    };
    eligible(engine, cursor, &selection.objects)?;
    let choice = &selection.choice;
    let action = action_choice(engine.rules_query(), cursor.subject.object())?;
    let required = usize::try_from(action.choose_count)
        .ok()?
        .min(choice.candidates.len());
    if choice.source != cursor.subject.object_opt()
        || choice.kind != ObjectGroupChoiceKind::CleanupDiscard
        || !choice.ordered
        || usize::try_from(choice.minimum).ok()? != required
        || choice.minimum != choice.maximum
        || selection.objects.len() > required
        || choice
            .candidates
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
            .len()
            != choice.candidates.len()
        || selection
            .objects
            .iter()
            .any(|card| !choice.candidates.contains(card))
    {
        return None;
    }
    Some(&selection.objects)
}

pub(in crate::game) fn payment_life(engine: &MagicEngine, subject: InFlightSubject) -> Option<u32> {
    let cursor = engine
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.subject == subject)?;
    eligible(engine, cursor, payment_queue(engine, cursor)?)
}

pub(in crate::game) fn restore_payment_queue(
    engine: &MagicEngine,
    cursor: &mut InFlightAction,
    cards: Vec<ObjectId>,
) -> Result<(), EngineFault> {
    let settlement = matches!(cursor.subject, InFlightSubject::ResolutionAbility(object)
        if is_ability(engine, object));
    if !settlement {
        return if cards.is_empty() {
            Ok(())
        } else {
            Err(EngineFault::InvalidInFlightChoices)
        };
    }
    eligible(engine, cursor, &cards).ok_or(EngineFault::InvalidInFlightChoices)?;
    let required = u32::try_from(cards.len()).map_err(|_| EngineFault::InvalidInFlightChoices)?;
    let mut candidates = cards.clone();
    candidates.sort_unstable();
    cursor.object_group_selections = vec![ObjectGroupSelection {
        choice: ObjectGroupChoiceSpec {
            source: cursor.subject.object_opt(),
            kind: ObjectGroupChoiceKind::CleanupDiscard,
            minimum: required,
            maximum: required,
            ordered: true,
            candidates,
        },
        objects: cards,
    }];
    Ok(())
}
