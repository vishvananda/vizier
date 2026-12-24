//! A draw replacement exposes only the currently inspected top-card domain.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{SemanticPendingObjectGroup, SemanticPendingSubject};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::InFlightSubject;
use crate::state::ObjectRole;
use crate::{CommandOrigin, MagicEngine, ObjectGroupChoiceSpec, SimulationError};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn inspected(engine: &MagicEngine, viewer: PlayerId) -> Option<Vec<ObjectId>> {
    let (player, spec) = current(engine)?;
    (engine.decision_authority(player) == Some(viewer)).then_some(spec.candidates)
}

fn current(engine: &MagicEngine) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let cursor = engine.in_flight.as_ref()?;
    let (player, spec) = crate::game::draw_selection_replacement::pending_choice(engine)?;
    if spec.candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return None;
    }
    if cursor.meta.origin != CommandOrigin::Player
        || engine.boundary_work.is_some()
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.spent_floating.is_empty()
        || cursor.mana_ability.is_some()
        || !cursor.object_group_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || engine.validate_in_flight().is_err()
    {
        return None;
    }
    match cursor.subject {
        InFlightSubject::SpecialAction(_) if cursor.evaluation.is_none() => {}
        InFlightSubject::ResolutionAbility(object) => {
            let rebuilt = match crate::game::resolution_evaluation::bounded_draws::progress(cursor)
            {
                Some(progress) => crate::game::resolution_evaluation::bounded_draws::rebuild_draw(
                    engine, object, progress, player, None,
                ),
                None => {
                    crate::game::resolution_evaluation::rebuild_draw_prefix(engine, object, player)
                }
            }
            .ok()?;
            if !cursor.evaluation.as_ref().is_some_and(|waiting| {
                crate::game::resolution_evaluation::same_pending(engine, &rebuilt, waiting)
            }) {
                return None;
            }
        }
        InFlightSubject::SpecialAction(_)
        | InFlightSubject::Cast(_)
        | InFlightSubject::CastBack(_)
        | InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::ResolutionSpell(_)
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::OpeningHand => return None,
    }
    Some((player, spec))
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingObjectGroup>, SimulationError> {
    let Some((player, spec)) = current(engine) else {
        return Ok(None);
    };
    if engine.decision_authority(player) != Some(context.view.viewer) {
        return Ok(None);
    }
    let cursor = engine
        .in_flight
        .as_ref()
        .ok_or(SimulationError::InvalidObservation)?;
    let subject = match cursor.subject {
        InFlightSubject::SpecialAction(effect) => SemanticPendingSubject::SpecialAction(
            *super::effect_handles(engine)?
                .get(&effect)
                .ok_or(SimulationError::IncompleteKnowledge)?,
        ),
        InFlightSubject::ResolutionAbility(object) => {
            let handle = context.bound_object(object)?;
            match engine.state.objects().get(object).map(|row| &row.role) {
                Some(ObjectRole::Spell(_)) => SemanticPendingSubject::ResolutionSpell(handle),
                Some(ObjectRole::StackAbility(_)) => {
                    SemanticPendingSubject::ResolutionAbility(handle)
                }
                Some(
                    ObjectRole::ZoneCard
                    | ObjectRole::Permanent(_)
                    | ObjectRole::InherentAbility(_)
                    | ObjectRole::Emblem { .. },
                )
                | None => return Ok(None),
            }
        }
        InFlightSubject::Cast(_)
        | InFlightSubject::CastBack(_)
        | InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::ResolutionSpell(_)
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::OpeningHand => return Ok(None),
    };
    let bind = |object| {
        super::object_group_choice::represented_handle(&engine.rules_query(), context, object)
    };
    Ok(Some(SemanticPendingObjectGroup {
        completed_sacrifice_slots: Vec::new(),
        optional_sacrifice_or_damage: false,
        mandatory_payment: false,
        mode_position: None,
        resource_payment: None,
        subject,
        combat_declaration: None,
        command_player: cursor.meta.player,
        decision_player: player,
        source: spec.source.map(bind).transpose()?,
        kind: spec.kind,
        minimum: spec.minimum,
        maximum: spec.maximum,
        ordered: spec.ordered,
        candidates: spec
            .candidates
            .into_iter()
            .map(bind)
            .collect::<Result<_, _>>()?,
        inspected: Vec::new(),
        prior: Vec::new(),
        prior_placements: Vec::new(),
    }))
}
