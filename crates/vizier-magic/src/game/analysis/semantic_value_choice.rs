//! Chooser-visible scalar decision with a recoverable production prefix.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{AnalysisHandle, SimulationError};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::game::resolution_each_player_ante;
use crate::state::{DecisionValue, EvaluationRequest, ObjectRole};
use crate::{CommandOrigin, MagicEngine};
use vizier_core::PlayerId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingValueChoice {
    pub subject: SemanticValueChoiceSubject,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub candidates: Vec<DecisionValue>,
    pub prior: Vec<DecisionValue>,
    /// Earlier life/counter/tap proposals are already committed in this graph.
    /// Rebuild their evaluator values without staging the proposals again.
    pub committed_prefix: bool,
    /// Earlier public query results whose current-state answers have changed.
    pub historical_queries: Vec<SemanticScalarQueryObservation>,
    /// Current iteration in a proven independent public-player loop. Earlier
    /// library selections and committed proposals are never replayed.
    pub player_iteration: Option<SemanticScalarPlayerIteration>,
    pub time_travel: Option<SemanticTimeTravelProgress>,
    pub counter_adjustments: Option<SemanticCounterAdjustmentProgress>,
    /// Settled wins for the chooser's current heads-or-tails offer.
    /// Replay requires the matching independently admitted history receipt.
    pub called_coin_wins: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticCounterAdjustmentProgress {
    pub current_kind: crate::state::CounterKindId,
    pub add: Vec<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticTimeTravelProgress {
    pub repetition: u16,
    pub prior: Vec<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticScalarPlayerIteration {
    pub players: Vec<PlayerId>,
    pub index: u32,
}

/// One public scalar query at a pinned, linear program instruction. The query
/// kind comes from the verified program, not from an untrusted opcode on wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticScalarQueryObservation {
    pub instruction: u32,
    pub player: PlayerId,
    pub value: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticValueChoiceSubject {
    Spell(AnalysisHandle),
    Ability(AnalysisHandle),
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingValueChoice>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let InFlightStage::ValueChoice { candidates } = &cursor.stage else {
        return Ok(None);
    };
    let InFlightSubject::ResolutionAbility(object) = cursor.subject else {
        return Ok(None);
    };
    if engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || crate::game::resolution_evaluation::public_library_piles::current(engine).is_some()
        || cursor.meta.origin != CommandOrigin::Player
        || engine.boundary_work.is_some()
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.spent_floating.is_empty()
        || cursor.mana_ability.is_some()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
        || candidates.is_empty()
        || candidates.len() > usize::from(u16::MAX)
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let handle = match context.bound_object(object) {
        Ok(handle) => handle,
        Err(SimulationError::IncompleteKnowledge) => return Ok(None),
        Err(error) => return Err(error),
    };
    let subject = match engine.state.objects().get(object).map(|row| &row.role) {
        Some(ObjectRole::Spell(_)) => SemanticValueChoiceSubject::Spell(handle),
        Some(ObjectRole::StackAbility(_)) => SemanticValueChoiceSubject::Ability(handle),
        Some(
            ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. },
        )
        | None => return Ok(None),
    };
    if matches!(subject, SemanticValueChoiceSubject::Spell(_))
        && resolution_each_player_ante::is_resolving(engine, object)
        && let Some(progress) =
            resolution_each_player_ante::progress(engine, object, cursor.decision_player)
    {
        return Ok(Some(SemanticPendingValueChoice {
            subject,
            command_player: cursor.meta.player,
            decision_player: cursor.decision_player,
            candidates: candidates.clone(),
            prior: Vec::new(),
            committed_prefix: false,
            historical_queries: Vec::new(),
            player_iteration: Some(progress),
            time_travel: None,
            counter_adjustments: None,
            called_coin_wins: None,
        }));
    }
    let Some(evaluation) = cursor.evaluation.as_ref() else {
        return Ok(None);
    };
    if let Some(EvaluationRequest::AdjustExistingCounters(request)) = evaluation.requests.front()
        && evaluation.requests.len() == 1
        && matches!(subject, SemanticValueChoiceSubject::Ability(_))
        && let Some(current_kind) = request.current_kind
    {
        return Ok(Some(SemanticPendingValueChoice {
            subject,
            command_player: cursor.meta.player,
            decision_player: cursor.decision_player,
            candidates: candidates.clone(),
            prior: Vec::new(),
            committed_prefix: false,
            historical_queries: Vec::new(),
            player_iteration: None,
            time_travel: None,
            counter_adjustments: Some(SemanticCounterAdjustmentProgress {
                current_kind,
                add: request.add.clone(),
            }),
            called_coin_wins: None,
        }));
    }
    if let Some(request) = crate::game::resolution_evaluation::called_coins::current(cursor) {
        return Ok(Some(SemanticPendingValueChoice {
            subject,
            command_player: cursor.meta.player,
            decision_player: cursor.decision_player,
            candidates: candidates.clone(),
            prior: Vec::new(),
            committed_prefix: false,
            historical_queries: Vec::new(),
            player_iteration: None,
            time_travel: None,
            counter_adjustments: None,
            called_coin_wins: Some(request.wins),
        }));
    }
    let Some(EvaluationRequest::ValueChoice(request)) = evaluation.requests.front() else {
        return Ok(None);
    };
    if evaluation.requests.len() != 1
        || request.player != cursor.decision_player
        || candidates
            .iter()
            .any(|candidate| candidate.domain() != request.domain)
    {
        return Ok(None);
    }
    let time_travel = crate::game::resolution_evaluation::recover_time_travel_prefix(
        engine,
        object,
        cursor.decision_player,
        evaluation,
    )
    .ok();
    let (prior, committed_prefix) = if time_travel.is_some() {
        (Vec::new(), false)
    } else if let Some((prior, committed)) =
        super::evaluation_prefix::scalar_prefix(engine, evaluation, cursor.decision_player)
    {
        (prior, committed)
    } else {
        return Ok(None);
    };
    let historical_queries = if committed_prefix {
        let Ok((rebuilt, true, historical_queries)) =
            crate::game::resolution_evaluation::recover_scalar_prefix(
                engine,
                object,
                cursor.decision_player,
                &prior,
                evaluation,
            )
        else {
            return Ok(None);
        };
        // Compare the entire continuation, including captures and invalid
        // values. Keep the effect-free export path out of this extra traversal.
        if rebuilt != *evaluation {
            return Ok(None);
        }
        historical_queries
    } else {
        Vec::new()
    };
    Ok(Some(SemanticPendingValueChoice {
        subject,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        candidates: candidates.clone(),
        prior,
        committed_prefix,
        historical_queries,
        player_iteration: None,
        time_travel,
        counter_adjustments: None,
        called_coin_wins: None,
    }))
}
