//! Chooser-visible outside-game component choice without allocator identities.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{
    AnalysisHandle, Context, SemanticEffectHandle, SemanticValueChoiceSubject, SimulationError,
};

#[path = "semantic_learn_component_choice.rs"]
mod learn;
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::resolution_evaluation;
use crate::state::{CardComponentId, EffectId};
use crate::{CommandOrigin, MagicEngine};
use vizier_content_magic::CardDefId;
use vizier_core::PlayerId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingComponentChoice {
    pub origin: SemanticComponentChoiceOrigin,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    /// Canonical definition multiset; physical component IDs stay on the host.
    pub candidates: Vec<CardDefId>,
    /// A nested game needs its enclosing state to rebuild this continuation.
    pub requires_enclosing_game: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticComponentChoiceOrigin {
    OutsideGame(SemanticEffectHandle),
    EvaluatedDraw {
        effect: SemanticEffectHandle,
        object: AnalysisHandle,
        remaining_draws: i64,
    },
    Learn(SemanticValueChoiceSubject),
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingComponentChoice>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let InFlightStage::ComponentChoice {
        source,
        candidates,
        chosen: None,
    } = &cursor.stage
    else {
        return Ok(None);
    };
    let draw = cursor
        .evaluation
        .as_ref()
        .and_then(crate::state::ProgramEvaluation::pending_draw);
    match cursor.subject {
        InFlightSubject::ResolutionAbility(_) if draw.is_none() => {
            return learn::export(engine, context);
        }
        InFlightSubject::ResolutionSpell(_) => return learn::export(engine, context),
        InFlightSubject::SpecialAction(_) | InFlightSubject::ResolutionAbility(_) => {}
        InFlightSubject::Cast(_)
        | InFlightSubject::CastBack(_)
        | InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => return Ok(None),
    }
    if engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || engine.boundary_work.is_some()
        || cursor.meta.origin != CommandOrigin::Player
        || cursor.boundary_damage.is_some()
        || candidates.len() < 2
        || candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let Some(effect) = resolution_evaluation::replacement_effect(engine, cursor) else {
        return Ok(None);
    };
    let Some((player, expected_source, expected)) =
        crate::game::outside_game_replacement::current_choice(engine, effect)
    else {
        return Ok(None);
    };
    if player != cursor.decision_player || *source != expected_source || *candidates != expected {
        return Ok(None);
    }
    let Some(origin) = replacement_origin(engine, context, cursor, effect)? else {
        return Ok(None);
    };
    Ok(Some(SemanticPendingComponentChoice {
        origin,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        candidates: component_definitions(engine, candidates)?,
        requires_enclosing_game: engine.state.active_game_id() != engine.state.root_game,
    }))
}

fn replacement_origin(
    engine: &MagicEngine,
    context: &Context,
    cursor: &InFlightAction,
    effect: EffectId,
) -> Result<Option<SemanticComponentChoiceOrigin>, SimulationError> {
    let effect = super::effects::effect_handles(engine)?
        .get(&effect)
        .copied()
        .ok_or(SimulationError::InvalidObservation)?;
    let Some(evaluation) = &cursor.evaluation else {
        return Ok(matches!(cursor.subject, InFlightSubject::SpecialAction(_))
            .then_some(SemanticComponentChoiceOrigin::OutsideGame(effect)));
    };
    let (InFlightSubject::ResolutionAbility(object), Some(draw)) =
        (cursor.subject, evaluation.pending_draw())
    else {
        return Ok(None);
    };
    let rebuilt = match resolution_evaluation::bounded_draws::progress(cursor) {
        Some(progress) => resolution_evaluation::bounded_draws::rebuild_draw(
            engine,
            object,
            progress,
            draw.player,
            Some(draw.count),
        ),
        None => {
            resolution_evaluation::rebuild_remaining_draws(engine, object, draw.player, draw.count)
        }
    };
    if !cursor.rule_replacement_selections.is_empty()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.spent_floating.is_empty()
        || cursor.mana_ability.is_some()
        || rebuilt.as_ref() != Ok(evaluation)
    {
        return Ok(None);
    }
    Ok(Some(SemanticComponentChoiceOrigin::EvaluatedDraw {
        effect,
        object: context.bound_object(object)?,
        remaining_draws: draw.count,
    }))
}

pub(in crate::game::analysis) fn component_definitions(
    engine: &MagicEngine,
    candidates: &[CardComponentId],
) -> Result<Vec<CardDefId>, SimulationError> {
    let mut definitions = candidates
        .iter()
        .map(|component| {
            engine
                .component_definition(*component)
                .ok_or(SimulationError::InvalidObservation)
        })
        .collect::<Result<Vec<_>, _>>()?;
    definitions.sort_unstable();
    Ok(definitions)
}
