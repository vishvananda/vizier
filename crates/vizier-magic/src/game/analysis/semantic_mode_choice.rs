#![forbid(clippy::wildcard_enum_match_arm)]
//! Chooser-visible modal continuation.

use super::{
    Closure, CommandOrigin, Context, InFlightStage, InFlightSubject, MagicEngine,
    SemanticPendingModes, SimulationError, pending_subject,
};

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
    closure: &mut Closure<'_>,
) -> Result<Option<SemanticPendingModes>, SimulationError> {
    use crate::game::resolution_evaluation::exile_play::faces;

    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let InFlightStage::Modes {
        minimum,
        maximum,
        modes,
        gift,
    } = &cursor.stage
    else {
        return Ok(None);
    };
    let public_face = faces::context(engine, cursor.subject, cursor.decision_player, modes)
        .is_some()
        && engine
            .card_definition(cursor.subject.object())
            .is_some_and(|card| faces::public_land_forms(&engine.pack, card));
    // Casting cards and activated abilities have not been announced. Their
    // source and options are the chooser's information until the decision
    // completes, even when another recipient sees the pending marker.
    if matches!(
        cursor.subject,
        InFlightSubject::Cast(_)
            | InFlightSubject::CastBack(_)
            | InFlightSubject::ActivatedAbility(_)
    ) && !public_face
        && engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
    {
        return Ok(None);
    }
    // These fields change how the cursor resumes. Never export a partial
    // continuation as though a fresh modal cursor would be equivalent.
    if !crate::game::collect_evidence_cast::valid_retained(engine, cursor)
        || engine.boundary_work.is_some()
        || cursor.meta.origin != CommandOrigin::Player
        || (cursor.evaluation.is_some()
            && !crate::game::resolution_evaluation::public_discover_cast(engine, cursor)
            && crate::game::resolution_evaluation::draw_cast::instruction(engine).is_none())
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
    {
        return Ok(None);
    }
    let suspended_payment = match cursor
        .mana_trigger_parent()
        .map_err(|_| SimulationError::InvalidObservation)?
    {
        Some(parent) => {
            if engine.decision_authority(cursor.decision_player) != Some(context.view.viewer) {
                return Ok(None);
            }
            let mut parent_engine = engine.clone();
            parent_engine.in_flight = Some(parent);
            let Some(payment) = super::pending_payment::export(&parent_engine, context, closure)?
            else {
                return Ok(None);
            };
            Some(Box::new(payment))
        }
        None => None,
    };
    let subject = if let Some(payment) = &suspended_payment {
        payment.subject
    } else {
        let Some(subject) = pending_subject(cursor, context)? else {
            return Ok(None);
        };
        subject
    };
    Ok(Some(SemanticPendingModes {
        suspended_payment,
        mana_ability: super::pending_cast::pending_mana_ability(cursor, context)?,
        offered: cursor.cast_choices.offered,
        waiver_declined: cursor.cast_choices.waiver_declined,
        collect_evidence: cursor
            .cast_choices
            .collect_evidence
            .as_ref()
            .map(|(minimum, selected)| {
                Ok::<_, SimulationError>((
                    *minimum,
                    selected
                        .iter()
                        .map(|reference| match reference {
                            crate::state::ObjectReference::Live(object) => {
                                context.bound_object(*object)
                            }
                            crate::state::ObjectReference::LastKnown(_) => {
                                Err(SimulationError::InvalidObservation)
                            }
                        })
                        .collect::<Result<_, _>>()?,
                ))
            })
            .transpose()?,
        gift: *gift,
        subject,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        minimum: *minimum,
        maximum: *maximum,
        modes: modes.clone(),
    }))
}
