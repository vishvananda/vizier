#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    AnalysisHandle, BTreeMap, InFlightAction, MagicEngine, ObjectId, PlayerId,
    SemanticReferenceGraph, SimulationError, pending_meta, record_pending,
};
use crate::state::{ObjectReference, TypedValue};
use crate::{SemanticEntryValue, SemanticPendingEntryValues};
pub(super) fn restore_entry_values(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    values: &SemanticPendingEntryValues,
    mill_seed: Option<crate::state::ProgramEvaluation>,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if !players.contains(&values.command_player)
        || !players.contains(&values.decision_player)
        || (values.effect_entry && values.land_play)
        || (values.land_face.is_some() && !values.land_play)
        || (values.land_copy.is_some()
            && (values.effect_entry || (values.land_play && values.chosen.first() != Some(&None))))
        || if values.land_play {
            !graph
                .recipient_hand
                .iter()
                .any(|card| card.handle == values.spell)
                && !graph
                    .visible_other_hands
                    .iter()
                    .any(|card| card.handle == values.spell)
                && !graph
                    .zones
                    .iter()
                    .any(|zone| zone.cards.iter().any(|card| card.handle == values.spell))
                && !graph
                    .visible_library
                    .iter()
                    .any(|card| card.handle == values.spell)
        } else {
            let on_stack = graph.stack.iter().any(|entry| {
                entry.object == values.spell && (entry.spell.is_some() || values.effect_entry)
            });
            // A card that returns from exile asks where it waits.
            let in_zone = values.effect_entry
                && graph
                    .zones
                    .iter()
                    .any(|zone| zone.cards.iter().any(|card| card.handle == values.spell));
            !on_stack && !in_zone
        }
    {
        return Err(Error::InvalidObservation);
    }
    let object = *bindings
        .get(&values.spell)
        .ok_or(Error::InvalidObservation)?;
    let mut meta = pending_meta(engine, values.command_player);
    if values.effect_entry {
        meta.origin = crate::game::CommandOrigin::System;
    }
    if !values.effect_entry
        && (!values.entry_integers.is_empty() || !values.prior_choices.is_empty())
    {
        return Err(Error::InvalidObservation);
    }
    // A spell states the object that it copies.
    let spell_copy = if let Some(source) = &values.land_copy
        && !values.land_play
    {
        let source = *bindings.get(source).ok_or(Error::InvalidObservation)?;
        Some(
            crate::game::copy_entry::prepared_copy(
                engine,
                object,
                values.decision_player,
                &[source],
            )
            .ok_or(Error::InvalidObservation)?,
        )
    } else if values.land_play {
        None
    } else {
        crate::game::entry_values::carried_copy(engine, object).cloned()
    };
    let mut cursor = if values.land_play {
        InFlightAction::for_land_entry_values(
            &engine.state,
            meta,
            values.decision_player,
            object,
            values.land_face,
        )
    } else {
        InFlightAction::for_entry_values(
            &engine.state,
            meta,
            object,
            values.decision_player,
            crate::game::in_flight::EntryValueProgress {
                chosen: Vec::new(),
                copy: spell_copy,
                designations: Vec::new(),
                copy_sources: Vec::new(),
            },
        )
    }
    .map_err(|_| Error::InvalidObservation)?;
    if values.land_play
        && let Some(source) = &graph.draw_cast_source
    {
        if source.command_player != values.command_player
            || source.selected != Some(values.spell)
            || source.player != values.decision_player
        {
            return Err(Error::InvalidObservation);
        }
        cursor.evaluation = Some(
            engine
                .in_flight
                .as_ref()
                .and_then(|parent| parent.evaluation.clone())
                .ok_or(Error::InvalidObservation)?,
        );
        cursor.refresh_hash();
    }
    if values.effect_entry {
        let subject = super::entry_question_subject(
            engine,
            crate::game::in_flight::InFlightSubject::ResolutionAbility(object),
        );
        let evaluation =
            crate::game::resolution_evaluation::entry_integer::rebuild_public_values_from(
                engine,
                subject,
                &values.entry_integers,
                &values
                    .prior_choices
                    .iter()
                    .map(|value| value.map(SemanticEntryValue::typed))
                    .collect::<Vec<_>>(),
                &[],
                &graph.entry_copy_answers(bindings)?,
                mill_seed,
            )
            .map_err(|_| Error::InvalidObservation)?;
        cursor.subject = subject;
        cursor.stage =
            crate::game::resolution_evaluation::prepared_entry_value_stage(engine, &evaluation)
                .map_err(|_| Error::InvalidObservation)?;
        cursor.evaluation = Some(evaluation);
        cursor.refresh_hash();
    }
    if !values.chosen.is_empty() {
        let mut chosen: Vec<_> = values
            .chosen
            .iter()
            .map(|value| value.map(SemanticEntryValue::typed))
            .collect();
        if values.land_play
            && let (Some(source), Some(first)) = (&values.land_copy, chosen.first_mut())
        {
            let source = *bindings.get(source).ok_or(Error::InvalidObservation)?;
            *first = Some(TypedValue::Object(ObjectReference::Live(source)));
        }
        cursor
            .advance_entry_values(chosen)
            .map_err(|_| Error::InvalidObservation)?;
    }
    let controlled_land =
        crate::game::controlled_play::land::entry_context(engine, &cursor).is_some();
    engine.in_flight = Some(cursor);
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    let pending = engine
        .pending_entry_value_decision()
        .ok_or(Error::InvalidObservation)?;
    if values.land_play && graph.draw_cast_source.is_none() && !controlled_land {
        let command = if values.land_face.is_some() {
            crate::MagicCommand::PlayBackFace { object }
        } else {
            crate::MagicCommand::PlayLand { object }
        };
        super::record_pending_command(engine, meta, command, pending);
    } else {
        record_pending(engine, meta, pending);
    }
    Ok(())
}
