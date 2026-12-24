//! The card that a spell revealed from a hand to pay its cost is public until
//! it leaves that hand (rules 701.20a and 400.2). A recipient graph states its
//! own viewer's knowledge alone, so the root gives this fact to the others.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{SemanticSetup, setup_error};
use crate::state::{
    KnowledgeMask, ObjectReference, ObjectRole, ObjectState, RulesSource, ZoneKind,
};
use crate::{MagicEngine, SimulationError};
use std::collections::BTreeSet;
use vizier_content_magic::AdditionalCostDefinition;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn restore(
    setup: &mut SemanticSetup,
    players: &[PlayerId],
) -> Result<(), SimulationError> {
    let engine = setup.engine();
    // A spell that resolved keeps its announcement in its retained snapshot,
    // so the card stays public while it stays in that hand. The work is
    // linear in the stack and the retained snapshots.
    let cards = engine
        .stack_objects()
        .iter()
        .copied()
        .filter_map(|spell| engine.rules_query().object(spell))
        .chain(
            engine
                .state
                .last_known
                .iter()
                .map(|(_, snapshot)| &snapshot.object),
        )
        .flat_map(|spell| revealed_cards(engine, spell))
        .collect::<BTreeSet<_>>();
    for card in cards {
        let engine = setup.engine();
        let uninformed = players
            .iter()
            .copied()
            .filter(|player| {
                !engine
                    .rules_query()
                    .object_knowledge(*player, card)
                    .contains(KnowledgeMask::DEFINITION)
            })
            .collect::<Vec<_>>();
        if uninformed.is_empty() {
            continue;
        }
        let events = crate::game::knowledge::objects_mutations(
            engine.rules_query(),
            &RulesSource::Object(ObjectReference::Live(card)),
            &uninformed,
            &[card],
        )
        .map_err(|_| SimulationError::InvalidObservation)?;
        setup.stage(events).map_err(setup_error)?;
    }
    Ok(())
}

/// The cards in its controller's hand that a paid behold or reveal cost names.
/// A spell records at most `MAX_ENUMERATED_OBJECT_POSITIONS` of them.
fn revealed_cards(engine: &MagicEngine, spell: &ObjectState) -> Vec<ObjectId> {
    let ObjectRole::Spell(state) = &spell.role else {
        return Vec::new();
    };
    // A retained spell is no live object, so its pinned face names its ability.
    let Some(ability) = engine.spell_ability(spell.id).or_else(|| {
        engine
            .pack
            .spell_ability_definition_for_face(spell.representation.card_like()?.face.face)
    }) else {
        return Vec::new();
    };
    // The chosen form of a branching spell can be what beholds.
    let printed = ability.additional_costs.as_slice();
    let mut costs = ability
        .mode_choice
        .as_ref()
        .and_then(|choice| crate::game::casting_branch::selected_mode_cost(choice, &state.choices))
        .filter(|_| printed.is_empty())
        .map_or(printed, |cost| cost.additional_costs.as_slice())
        .to_vec();
    if crate::game::additional_cost::counted::expand(&mut costs, &state.choices).is_none() {
        return Vec::new();
    }
    let named = match costs.as_slice() {
        // The first object of a behold is its witness.
        [AdditionalCostDefinition::Behold { .. }] => 1,
        [AdditionalCostDefinition::RevealCardsFromHand { count, .. }] => usize::from(*count),
        _ => 0,
    };
    state
        .choices
        .ordered_objects
        .iter()
        .take(named)
        .filter_map(|reference| match reference {
            ObjectReference::Live(card) => Some(*card),
            ObjectReference::LastKnown(_) => None,
        })
        .filter(|card| engine.object_in_player_region(*card, ZoneKind::Hand, state.controller))
        .collect()
}
