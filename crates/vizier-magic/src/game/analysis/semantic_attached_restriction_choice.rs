//! Public payment selections for a static restriction's special action.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::analysis::simulation_actions::Context;
use crate::game::attached_restriction_ignore;
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::{
    CommandOrigin, MagicEngine, SemanticObjectChoiceOrigin, SemanticPendingObjectChoice,
    SemanticPendingSubject, SimulationError,
};
use std::collections::BTreeMap;

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
    cursor: &InFlightAction,
) -> Result<Option<SemanticPendingObjectChoice>, SimulationError> {
    let action = match cursor.subject {
        InFlightSubject::ActivatedAbility(action) => action,
        InFlightSubject::Cast(_)
        | InFlightSubject::CastBack(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::ResolutionAbility(_)
        | InFlightSubject::ResolutionSpell(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => return Ok(None),
    };
    let InFlightStage::ObjectChoice { candidates, chosen } = &cursor.stage else {
        return Ok(None);
    };
    if engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || cursor.meta.origin != CommandOrigin::Player
        || engine.boundary_work.is_some()
        || candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || chosen.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS
        || attached_restriction_ignore::controller(engine, action) != Some(cursor.meta.player)
        || attached_restriction_ignore::cursor_for_prefix(engine, cursor.meta, action, chosen)
            .as_ref()
            != Ok(cursor)
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let bind = |objects: &[vizier_core::ObjectId]| {
        objects
            .iter()
            .map(|object| context.bound_object(*object))
            .collect::<Result<Vec<_>, _>>()
    };
    let mut candidates = bind(candidates)?;
    candidates.sort_unstable();
    Ok(Some(SemanticPendingObjectChoice {
        subject: SemanticPendingSubject::ActivatedAbility {
            source: context.bound_object(action.source)?,
            ability_ordinal: action.ability_ordinal,
        },
        origin: SemanticObjectChoiceOrigin::Direct,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        candidates,
        chosen: bind(chosen)?,
        retained_candidates: BTreeMap::new(),
        inspected: Vec::new(),
        ordered_inspection: Vec::new(),
        explicit_look: false,
    }))
}
