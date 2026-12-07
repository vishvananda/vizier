//! Bind a completed production request and prove its dry reconstruction.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{SemanticDiscardPlacementOrigin, SemanticPendingDiscardPlacement};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::state::ObjectRole;
use crate::{CommandOrigin, MagicEngine, SemanticPendingSubject, SimulationError};

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingDiscardPlacement>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let object = match cursor.subject {
        InFlightSubject::ResolutionAbility(object) | InFlightSubject::ResolutionSpell(object) => {
            object
        }
        InFlightSubject::Cast(_)
        | InFlightSubject::CastBack(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => return Ok(None),
    };
    let InFlightStage::DiscardPlacementChoice {
        source: Some(source),
        cards,
    } = &cursor.stage
    else {
        return Ok(None);
    };
    if engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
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
        || !cursor.random_discard_witnesses.is_empty()
        || engine.validate_in_flight().is_err()
        || crate::game::discard_replacement::discard_source(
            engine.rules_query(),
            cursor.decision_player,
        )
        .ok()
        .flatten()
            != Some(*source)
    {
        return Ok(None);
    }
    let Some(evaluation) = &cursor.evaluation else {
        return Ok(None);
    };
    let origin = [
        SemanticDiscardPlacementOrigin::EvaluatedDiscard,
        SemanticDiscardPlacementOrigin::DrawObservation,
    ]
    .into_iter()
    .find(|origin| {
        crate::game::resolution_evaluation::rebuild_discard_placement_prefix(
            engine,
            object,
            cursor.decision_player,
            cards,
            *origin,
        )
        .ok()
        .as_ref()
            == Some(evaluation)
    });
    let Some(origin) = origin else {
        return Ok(None);
    };
    let handle = context.bound_object(object)?;
    let role = engine.state.objects().get(object).map(|row| &row.role);
    let subject = match cursor.subject {
        InFlightSubject::ResolutionSpell(_) if matches!(role, Some(ObjectRole::Spell(_))) => {
            SemanticPendingSubject::ResolutionSpell(handle)
        }
        // The native evaluated loop also represents a resolving spell as an
        // ability cursor. Export its real stack role only for the exact
        // revealed-hand mode reconstructed above.
        InFlightSubject::ResolutionAbility(_)
            if matches!(role, Some(ObjectRole::Spell(_)))
                && origin == SemanticDiscardPlacementOrigin::EvaluatedDiscard
                && evaluation.mode_ordinal == Some(1)
                && engine
                    .pack
                    .verified_program(evaluation.program)
                    .is_some_and(|(program, _)| {
                        crate::game::program_action::contains(
                            &program.operations,
                            vizier_rules::ActionKind::RevealHandSpellDiscardByChooser,
                        )
                    }) =>
        {
            SemanticPendingSubject::ResolutionSpell(handle)
        }
        InFlightSubject::ResolutionAbility(_)
            if matches!(role, Some(ObjectRole::StackAbility(_))) =>
        {
            SemanticPendingSubject::ResolutionAbility(handle)
        }
        InFlightSubject::ResolutionSpell(_)
        | InFlightSubject::ResolutionAbility(_)
        | InFlightSubject::Cast(_)
        | InFlightSubject::CastBack(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => return Ok(None),
    };
    Ok(Some(SemanticPendingDiscardPlacement {
        subject,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        source: context.bound_object(*source)?,
        cards: cards
            .iter()
            .map(|card| context.bound_object(*card))
            .collect::<Result<_, _>>()?,
        prior: Vec::new(),
        prior_placements: Vec::new(),
        random_count: 0,
        origin,
    }))
}
