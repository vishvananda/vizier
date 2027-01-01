#![forbid(clippy::wildcard_enum_match_arm)]
//! First chooser-visible turn or spell draw replacement with public sources.

use super::{AnalysisHandle, SimulationError};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightStage, InFlightSubject, RuleReplacementProposal};
use crate::{CommandOrigin, MagicEngine, ReplacementChoiceKind};
use vizier_core::PlayerId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingDrawReplacement {
    /// A visible resolving stack object, or the ordinary turn-boundary draw.
    pub stack_object: Option<AnalysisHandle>,
    /// Remaining occurrences in the evaluated draw request, including this one.
    pub remaining_draws: Option<i64>,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub draw_player: PlayerId,
    pub occurrence: u32,
    /// Production source option order.
    pub options: Vec<AnalysisHandle>,
    /// Earlier choices in this draw request, in answer order. Other players'
    /// answers are retained only for proved public reveal choices and payments.
    pub prior: Vec<SemanticDrawReplacementAnswer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticDrawReplacementAnswer {
    pub player: PlayerId,
    pub occurrence: u32,
    /// None means the chooser declined the offer.
    pub source: Option<AnalysisHandle>,
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingDrawReplacement>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let InFlightStage::ReplacementChoice { proposal, options } = &cursor.stage else {
        return Ok(None);
    };
    let RuleReplacementProposal::Draw {
        player: draw_player,
        occurrence,
    } = proposal
    else {
        return Ok(None);
    };
    if (engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        && !crate::game::dredge::public_choice(engine, *draw_player, options))
        || engine.boundary_work.is_some()
        || cursor.meta.origin != CommandOrigin::Player
        || cursor.boundary_damage.is_some()
        || cursor.rule_replacement_selections.len() > 64
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.spent_floating.is_empty()
        || cursor.mana_ability.is_some()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || options.is_empty()
        || options.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let stack_object = match cursor.subject {
        InFlightSubject::TurnBoundary | InFlightSubject::ResolutionAbility(_) => {
            if let Some(object) = engine.stack_objects().last().copied() {
                if !matches!(
                    engine.state.objects().get(object).map(|row| &row.role),
                    Some(
                        crate::state::ObjectRole::Spell(_)
                            | crate::state::ObjectRole::StackAbility(_)
                    )
                ) {
                    return Ok(None);
                }
                Some(context.bound_object(object)?)
            } else {
                None
            }
        }
        InFlightSubject::Cast(_)
        | InFlightSubject::CastBack(_)
        | InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::ResolutionSpell(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::OpeningHand => return Ok(None),
    };
    let mut prior = Vec::with_capacity(cursor.rule_replacement_selections.len());
    for (index, selection) in cursor.rule_replacement_selections.iter().enumerate() {
        let RuleReplacementProposal::Draw { player, occurrence } = selection.proposal else {
            return Ok(None);
        };
        let prefix = &cursor.rule_replacement_selections[..index];
        let Some((_, offered)) =
            crate::game::skip_replacement::current_draw_choice(engine, &selection.proposal, prefix)
        else {
            return Ok(None);
        };
        let chooser = crate::game::skip_replacement::draw_choice_player(
            engine,
            &selection.proposal,
            &offered,
            prefix,
        );
        if selection
            .selected
            .is_some_and(|selected| !offered.contains(&selected))
            || (chooser != context.view.viewer
                && crate::game::skip_replacement::public_draw_replacement_chooser(
                    engine,
                    &selection.proposal,
                    &offered,
                    prefix,
                ) != Some(chooser))
        {
            return Ok(None);
        }
        let source = match selection.selected {
            Some(selected) if selected.kind == ReplacementChoiceKind::SkipDraw => {
                let Some(source) = selected.source else {
                    return Ok(None);
                };
                match context.bound_object(source) {
                    Ok(handle) => Some(handle),
                    Err(SimulationError::IncompleteKnowledge) => return Ok(None),
                    Err(error) => return Err(error),
                }
            }
            Some(crate::PendingReplacementOption {
                kind:
                    ReplacementChoiceKind::SkipDraw
                    | ReplacementChoiceKind::SkipTurn
                    | ReplacementChoiceKind::LifeGainWithDraw
                    | ReplacementChoiceKind::LifeGainAsLoss
                    | ReplacementChoiceKind::LifeGainPrevented
                    | ReplacementChoiceKind::DeathExile
                    | ReplacementChoiceKind::DeathReturnToHand
                    | ReplacementChoiceKind::DeathToLibrary
                    | ReplacementChoiceKind::Regeneration
                    | ReplacementChoiceKind::UmbraArmor
                    | ReplacementChoiceKind::AuraIndestructible
                    | ReplacementChoiceKind::DestructionRemoveDamage
                    | ReplacementChoiceKind::ShieldCounter
                    | ReplacementChoiceKind::CountMultiplied
                    | ReplacementChoiceKind::CountIncreased
                    | ReplacementChoiceKind::CountHalved
                    | ReplacementChoiceKind::CopyAttachedTokens
                    | ReplacementChoiceKind::MayCopyCreatureTokens
                    | ReplacementChoiceKind::TokenCopyCreature
                    | ReplacementChoiceKind::CountOfTokens,
                ..
            }) => return Ok(None),
            None => None,
        };
        prior.push(SemanticDrawReplacementAnswer {
            player,
            occurrence,
            source,
        });
    }
    // The fresh root runs the production turn advance or stack resolution and
    // compares its resulting options with these recipient-bound sources.
    let bound = options
        .iter()
        .map(|option| {
            if option.kind != ReplacementChoiceKind::SkipDraw {
                return Err(SimulationError::IncompleteKnowledge);
            }
            option
                .source
                .ok_or(SimulationError::IncompleteKnowledge)
                .and_then(|source| context.bound_object(source))
        })
        .collect::<Result<Vec<_>, _>>();
    match bound {
        Ok(options) => Ok(Some(SemanticPendingDrawReplacement {
            stack_object,
            remaining_draws: cursor
                .evaluation
                .as_ref()
                .and_then(crate::state::ProgramEvaluation::pending_draw)
                .map(|request| request.count),
            command_player: cursor.meta.player,
            decision_player: cursor.decision_player,
            draw_player: *draw_player,
            occurrence: *occurrence,
            options,
            prior,
        })),
        Err(SimulationError::IncompleteKnowledge) => Ok(None),
        Err(error) => Err(error),
    }
}
