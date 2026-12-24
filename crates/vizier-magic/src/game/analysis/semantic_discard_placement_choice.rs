//! Chooser-visible discard placement with rebound production provenance.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::object_group_choice::{bound_prior, represented_handle};
use super::{AnalysisHandle, SemanticPendingSubject, SemanticPriorObjectGroup, SimulationError};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::{CommandOrigin, MagicEngine};
use vizier_core::PlayerId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingDiscardPlacement {
    pub subject: SemanticPendingSubject,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub source: AnalysisHandle,
    pub cards: Vec<AnalysisHandle>,
    pub prior: Vec<SemanticPriorObjectGroup>,
    pub prior_placements: Vec<SemanticPriorDiscardPlacement>,
    /// Zero for direct multiplayer discards; a positive requested random-discard count otherwise.
    pub random_count: u32,
    pub origin: SemanticDiscardPlacementOrigin,
}

/// A buffered placement known to this recipient's decision authority. Foreign
/// selections and topdeck order remain root hypotheses until moves commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPriorDiscardPlacement {
    pub decision_player: PlayerId,
    pub source: AnalysisHandle,
    pub cards: Vec<AnalysisHandle>,
    pub library_top: Vec<AnalysisHandle>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticDiscardPlacementOrigin {
    /// Direct multiplayer or random-discard provenance owners.
    Legacy,
    /// A pinned evaluated discard request whose full selection is retained, or
    /// the discard of a generic program or of a spell that has not yet moved
    /// its cards.
    EvaluatedDiscard,
    /// The last card drawn by a pinned reveal-and-discard instruction.
    DrawObservation,
}

#[path = "semantic_evaluated_discard_placement.rs"]
mod evaluated;

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingDiscardPlacement>, SimulationError> {
    if let Some(choice) = export_multiplayer(engine, context)? {
        return Ok(Some(choice));
    }
    if let Some(choice) = evaluated::export(engine, context)? {
        return Ok(Some(choice));
    }
    if let Some(choice) = export_spell(engine, context)? {
        return Ok(Some(choice));
    }
    export_random(engine, context)
}

/// A spell that resolves without the program evaluator waits at the turn
/// boundary with nothing performed. The pass that resolves it makes the pause
/// again, which is how a root restores it.
fn export_spell(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingDiscardPlacement>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let (
        InFlightSubject::TurnBoundary,
        InFlightStage::DiscardPlacementChoice {
            source: Some(source),
            cards,
        },
    ) = (cursor.subject, &cursor.stage)
    else {
        return Ok(None);
    };
    if engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || cursor.meta.origin != CommandOrigin::Player
        || engine.boundary_work.is_some()
        || cursor.evaluation.is_some()
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.spent_floating.is_empty()
        || cursor.mana_ability.is_some()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
        || !cursor.random_discard_witnesses.is_empty()
        || cards.is_empty()
        || cards.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || engine.active_flow().stack.resolving.is_some()
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let Some(spell) = engine
        .objects_in(engine.location(crate::state::ZoneKind::Stack, None))
        .last()
        .copied()
        .filter(|object| {
            matches!(
                engine.state.objects().get(*object).map(|row| &row.role),
                Some(crate::state::ObjectRole::Spell(_))
            )
        })
    else {
        return Ok(None);
    };
    let query = engine.rules_query();
    let bind = |object| represented_handle(&query, context, object);
    let source = match bind(*source) {
        Ok(handle) => handle,
        Err(SimulationError::IncompleteKnowledge) => return Ok(None),
        Err(error) => return Err(error),
    };
    let cards = match cards
        .iter()
        .copied()
        .map(bind)
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(cards) => cards,
        Err(SimulationError::IncompleteKnowledge) => return Ok(None),
        Err(error) => return Err(error),
    };
    let subject = SemanticPendingSubject::ResolutionSpell(context.bound_object(spell)?);
    Ok(Some(SemanticPendingDiscardPlacement {
        subject,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        source,
        cards,
        prior: Vec::new(),
        prior_placements: Vec::new(),
        random_count: 0,
        origin: SemanticDiscardPlacementOrigin::EvaluatedDiscard,
    }))
}

fn export_multiplayer(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingDiscardPlacement>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let (
        InFlightSubject::ResolutionSpell(spell) | InFlightSubject::ResolutionAbility(spell),
        InFlightStage::DiscardPlacementChoice {
            source: Some(source),
            cards,
        },
    ) = (cursor.subject, &cursor.stage)
    else {
        return Ok(None);
    };
    if !crate::game::multiplayer_group_history::supports(engine, spell)
        || engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || cursor.meta.origin != CommandOrigin::Player
        || engine.boundary_work.is_some()
        || cursor.evaluation.is_some()
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.spent_floating.is_empty()
        || cursor.mana_ability.is_some()
        || cursor.object_group_selections.is_empty()
        || cursor.object_group_selections.len() > 64
        || !cursor.rule_replacement_selections.is_empty()
        || cards.is_empty()
        || cards.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || engine.validate_in_flight().is_err()
        || crate::game::multiplayer_group_history::current_discard_placement(engine, spell)
            != Some((cursor.decision_player, *source, cards.clone()))
    {
        return Ok(None);
    }
    let query = engine.rules_query();
    let bind = |object| represented_handle(&query, context, object);
    let source = match bind(*source) {
        Ok(handle) => handle,
        Err(SimulationError::IncompleteKnowledge) => return Ok(None),
        Err(error) => return Err(error),
    };
    let cards = match cards
        .iter()
        .copied()
        .map(bind)
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(cards) => cards,
        Err(SimulationError::IncompleteKnowledge) => return Ok(None),
        Err(error) => return Err(error),
    };
    let prior = match bound_prior(engine, context, cursor) {
        Ok(prior) => prior,
        Err(SimulationError::IncompleteKnowledge) => return Ok(None),
        Err(error) => return Err(error),
    };
    let Some(subject) = super::pending_subject(cursor, context)? else {
        return Ok(None);
    };
    Ok(Some(SemanticPendingDiscardPlacement {
        subject,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        source,
        cards,
        prior,
        prior_placements: super::placement_prefix::bound_prior(engine, context, cursor)?,
        random_count: 0,
        origin: SemanticDiscardPlacementOrigin::Legacy,
    }))
}

fn export_random(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingDiscardPlacement>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let (
        InFlightSubject::TurnBoundary,
        InFlightStage::DiscardPlacementChoice {
            source: Some(source),
            cards,
        },
    ) = (cursor.subject, &cursor.stage)
    else {
        return Ok(None);
    };
    let [witness] = cursor.random_discard_witnesses.as_slice() else {
        return Ok(None);
    };
    if engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || cursor.meta.origin != CommandOrigin::Player
        || engine.boundary_work.is_some()
        || cursor.evaluation.is_some()
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.spent_floating.is_empty()
        || cursor.mana_ability.is_some()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
        || witness.player != cursor.decision_player
        || witness.cause != crate::state::DiscardCause::Effect
        || witness.event.selected != *cards
        || witness.event.rng_before != engine.state.rng
        || cards.is_empty()
        || cards.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || engine.active_flow().stack.resolving.is_some()
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let Some(spell) = engine
        .objects_in(engine.location(crate::state::ZoneKind::Stack, None))
        .last()
        .copied()
    else {
        return Ok(None);
    };
    let Ok(random_count) = u32::try_from(witness.count) else {
        return Ok(None);
    };
    let query = engine.rules_query();
    let bind = |object| represented_handle(&query, context, object);
    let source = match bind(*source) {
        Ok(handle) => handle,
        Err(SimulationError::IncompleteKnowledge) => return Ok(None),
        Err(error) => return Err(error),
    };
    let cards = match cards
        .iter()
        .copied()
        .map(bind)
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(cards) => cards,
        Err(SimulationError::IncompleteKnowledge) => return Ok(None),
        Err(error) => return Err(error),
    };
    let subject = SemanticPendingSubject::ResolutionSpell(context.bound_object(spell)?);
    Ok(Some(SemanticPendingDiscardPlacement {
        subject,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        source,
        cards,
        prior: Vec::new(),
        prior_placements: Vec::new(),
        random_count,
        origin: SemanticDiscardPlacementOrigin::Legacy,
    }))
}
