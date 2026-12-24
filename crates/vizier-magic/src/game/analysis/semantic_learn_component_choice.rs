//! Export the choice of a card from outside the game that an instruction
//! waits on, only after exact reconstruction of its evaluation.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::super::{Context, SemanticValueChoiceSubject};
use super::{SemanticComponentChoiceOrigin, SemanticPendingComponentChoice, component_definitions};
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::state::ObjectRole;
use crate::{CommandOrigin, MagicEngine, SimulationError};

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingComponentChoice>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let InFlightStage::ComponentChoice {
        candidates,
        chosen: None,
        ..
    } = &cursor.stage
    else {
        return Ok(None);
    };
    let object = match cursor.subject {
        InFlightSubject::ResolutionSpell(object) | InFlightSubject::ResolutionAbility(object) => {
            object
        }
        InFlightSubject::Cast(_)
        | InFlightSubject::CastBack(_)
        | InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => return Ok(None),
    };
    if engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || cursor.meta.origin != CommandOrigin::Player
        || engine.boundary_work.is_some()
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let rebuilt = crate::game::resolution_evaluation::outside_card::rebuild(
        engine,
        object,
        cursor.decision_player,
    )
    .map_err(|_| SimulationError::InvalidObservation)?;
    if !cursor.evaluation.as_ref().is_some_and(|waiting| {
        *waiting == rebuilt
            || crate::game::resolution_evaluation::equivalent_region_card_pending(
                engine, &rebuilt, waiting,
            )
    }) {
        return Ok(None);
    }
    let handle = context.bound_object(object)?;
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
    Ok(Some(SemanticPendingComponentChoice {
        origin: SemanticComponentChoiceOrigin::Learn(subject),
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        candidates: component_definitions(engine, candidates)?,
        requires_enclosing_game: engine.state.active_game_id() != engine.state.root_game,
    }))
}
