//! Recipient-visible identities in private hands and libraries.

use std::collections::BTreeSet;

use super::{SemanticHandCard, SemanticRevealedDrawCard, SemanticVisibleHandCard, SimulationError};
use crate::game::analysis::simulation_actions::Context;
use crate::state::ZoneKind;
use crate::{AnalysisHandle, MagicEngine};
use vizier_core::ObjectId;

pub(super) fn visible_recipient_hand(
    context: &Context,
) -> Result<Vec<SemanticHandCard>, SimulationError> {
    let own_hand = context
        .view
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(context.view.viewer))
        .ok_or(SimulationError::IncompleteKnowledge)?;
    if own_hand.cards.len() != own_hand.count as usize {
        return Err(SimulationError::IncompleteKnowledge);
    }
    let mut cards = own_hand
        .cards
        .iter()
        .map(|card| {
            Ok(SemanticHandCard {
                handle: context.handle(card.handle)?,
                definition: card.definition,
                perpetual: Vec::new(),
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    cards.sort_unstable_by_key(|card| card.handle);
    Ok(cards)
}

pub(super) fn revealed_draws(
    engine: &MagicEngine,
    context: &Context,
) -> Result<
    (
        Option<SemanticRevealedDrawCard>,
        Vec<SemanticRevealedDrawCard>,
    ),
    SimulationError,
> {
    let Some(visible) = crate::game::skip_replacement::pending_revealed_draws(engine) else {
        return Ok((None, Vec::new()));
    };
    let current_object = crate::game::skip_replacement::pending_revealed_draw(engine);
    let current = current_object
        .map(|object| revealed_draw_card(engine, context, object))
        .transpose()?;
    let mut prior = Vec::new();
    for earlier in visible {
        if Some(earlier) != current_object {
            prior.push(revealed_draw_card(engine, context, earlier)?);
        }
    }
    if prior.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(SimulationError::WorkBudget);
    }
    Ok((current, prior))
}

fn revealed_draw_card(
    engine: &MagicEngine,
    context: &Context,
    object: ObjectId,
) -> Result<SemanticRevealedDrawCard, SimulationError> {
    let owner = engine
        .owner(object)
        .ok_or(SimulationError::IncompleteKnowledge)?;
    let definition = engine
        .recipient_definition(context.view.viewer, object)
        .ok_or(SimulationError::IncompleteKnowledge)?;
    let library = engine.objects_in(engine.location(ZoneKind::Library, Some(owner)));
    let depth = library
        .iter()
        .rev()
        .position(|candidate| *candidate == object)
        .and_then(|position| u32::try_from(position).ok())
        .ok_or(SimulationError::IncompleteKnowledge)?;
    Ok(SemanticRevealedDrawCard {
        handle: context.bound_object(object)?,
        definition,
        owner,
        depth,
        perpetual: Vec::new(),
    })
}

pub(super) fn visible_library_cards(
    engine: &MagicEngine,
    context: &Context,
    already_bound: &BTreeSet<AnalysisHandle>,
) -> Result<Vec<SemanticRevealedDrawCard>, SimulationError> {
    let mut rows = Vec::new();
    let query = engine.rules_query();
    let mut inspected = crate::game::resolution_evaluation::evaluated_library_inspection(
        engine,
        context.view.viewer,
    )
    .map(|(_, objects)| objects.into_iter().collect::<BTreeSet<_>>())
    .unwrap_or_default();
    inspected.extend(
        super::draw_group_choice::inspected(engine, context.view.viewer).unwrap_or_default(),
    );
    inspected.extend(crate::game::projection::offered_cards_inspection(
        engine,
        context.view.viewer,
    ));
    for zone in &context.view.zones {
        if zone.kind != ZoneKind::Library {
            continue;
        }
        for card in &zone.cards {
            let handle = context.handle(card.handle)?;
            if already_bound.contains(&handle) {
                continue;
            }
            let object = context.object(handle)?;
            let state = query
                .object(object)
                .ok_or(SimulationError::InvalidObservation)?;
            let region = query
                .active_game()
                .regions
                .get(state.location.region)
                .ok_or(SimulationError::InvalidObservation)?;
            let index = region
                .loose_objects
                .iter()
                .rposition(|candidate| *candidate == object)
                .ok_or(SimulationError::InvalidObservation)?;
            if !query
                .object_knowledge(context.view.viewer, object)
                .contains(crate::state::KnowledgeMask::POSITION)
                && !crate::game::projection::library_position_visible_by_policy(
                    region,
                    context.view.viewer,
                    index,
                )
                && !inspected.contains(&object)
                && !crate::game::library_top_permission::visible_top(
                    engine,
                    context.view.viewer,
                    object,
                )
            {
                return Err(SimulationError::IncompleteKnowledge);
            }
            let row = revealed_draw_card(engine, context, object)?;
            if row.owner != card.owner || row.definition != card.definition {
                return Err(SimulationError::InvalidObservation);
            }
            rows.push(row);
            if rows.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
                return Err(SimulationError::WorkBudget);
            }
        }
    }
    Ok(rows)
}

pub(super) fn visible_other_hands(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Vec<SemanticVisibleHandCard>, SimulationError> {
    let mut rows = Vec::new();
    for zone in &context.view.zones {
        if zone.kind != ZoneKind::Hand || zone.owner == Some(context.view.viewer) {
            continue;
        }
        let owner = zone.owner.ok_or(SimulationError::IncompleteKnowledge)?;
        for card in &zone.cards {
            let handle = context.handle(card.handle)?;
            let object = context.object(handle)?;
            if card.owner != owner
                || engine.recipient_definition(context.view.viewer, object) != Some(card.definition)
            {
                return Err(SimulationError::InvalidObservation);
            }
            rows.push(SemanticVisibleHandCard {
                handle,
                definition: card.definition,
                owner,
                perpetual: Vec::new(),
            });
            if rows.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
                return Err(SimulationError::WorkBudget);
            }
        }
    }
    rows.sort_unstable_by_key(|card| (card.owner, card.handle));
    Ok(rows)
}
