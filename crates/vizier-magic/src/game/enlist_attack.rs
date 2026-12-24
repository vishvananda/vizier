//! Enlist choices are part of declaration, before anyone receives priority.
//! The choice is not a target, and each instance may tap a different creature.
use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ObjectGroupChoiceKind,
};
use crate::state::{
    MagicEventKind, ObjectReference, ObjectRole, PerformedKeywordAction, TypedValue, ZoneKind,
};
use vizier_content_magic::{AbilityDefinition, PermanentType};
use vizier_core::ObjectId;

fn instances(
    engine: &MagicEngine,
    attackers: &[ObjectId],
) -> Result<Vec<(ObjectId, AbilityDefinition)>, EngineFault> {
    let mut result = Vec::new();
    for source in attackers {
        let current = engine
            .current_characteristics(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        let instances = engine
            .rules_query()
            .ability_instances(*source, &current.abilities, |ability| {
                vizier_content_magic::is_enlist_keyword(engine.pack.catalog(), ability)
            })
            .map_err(|_| EngineFault::Characteristics)?;
        result.extend(
            instances
                .into_iter()
                .map(|ability| (*source, ability.clone())),
        );
    }
    Ok(result)
}

fn choice(
    engine: &MagicEngine,
    source: ObjectId,
    attackers: &[ObjectId],
    used: &[ObjectId],
) -> ObjectGroupChoiceSpec {
    let candidates: Vec<_> = engine.objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter().copied().filter(|object| {
            !attackers.contains(object) && !used.contains(object)
                && engine.controller(*object) == engine.controller(source)
                && engine.object_has_permanent_type(*object, PermanentType::Creature).unwrap_or(false)
                && engine.state.objects().get(*object).is_some_and(|state|
                    matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.tapped && !permanent.phased_out))
                && (engine.object_has_keyword(*object, "Haste")
                    || engine.controller(source).is_some_and(|player|
                        engine.rules_query().continuously_controlled_since_turn_start(*object, player)))
        }).collect();
    let maximum = u32::from(!candidates.is_empty());
    ObjectGroupChoiceSpec {
        source: Some(source),
        kind: ObjectGroupChoiceKind::CostPayment,
        minimum: 0,
        maximum,
        ordered: false,
        candidates,
    }
}

fn selections(
    engine: &MagicEngine,
) -> impl Iterator<Item = &super::in_flight::ObjectGroupSelection> {
    engine
        .in_flight
        .iter()
        .flat_map(|cursor| &cursor.object_group_selections)
        .filter(|row| {
            row.choice.kind == ObjectGroupChoiceKind::CostPayment && row.choice.source.is_some()
        })
}

/// Recompute every prior domain as well as the next one. An earlier enlisted
/// creature is unavailable to later instances even though nothing commits yet.
fn next_choice(
    engine: &MagicEngine,
    attackers: &[ObjectId],
) -> Result<Option<ObjectGroupChoiceSpec>, EngineFault> {
    let instances = instances(engine, attackers)?;
    let rows: Vec<_> = selections(engine).collect();
    if rows.len() > instances.len() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut used = Vec::new();
    for ((source, _), row) in instances.iter().zip(&rows) {
        if row.choice != choice(engine, *source, attackers, &used)
            || row.objects.len() > 1
            || row
                .objects
                .iter()
                .any(|object| !row.choice.candidates.contains(object))
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        used.extend(&row.objects);
    }
    Ok(instances
        .get(rows.len())
        .map(|(source, _)| choice(engine, *source, attackers, &used)))
}

pub(super) fn reserved_sources(engine: &MagicEngine) -> Vec<ObjectId> {
    selections(engine)
        .flat_map(|row| row.objects.iter().copied())
        .collect()
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    attackers: &[ObjectId],
) -> Option<MagicOutcome> {
    match next_choice(engine, attackers) {
        Ok(Some(choice)) => Some(super::in_flight::suspend_object_group_choice(
            engine,
            meta,
            meta.player,
            InFlightSubject::TurnBoundary,
            choice,
        )),
        Ok(None) => None,
        Err(error) => Some(faulted(error)),
    }
}

pub(super) fn is_pending(engine: &MagicEngine, cursor: &InFlightAction) -> bool {
    cursor.subject == InFlightSubject::TurnBoundary
        && matches!(
            cursor.stage,
            InFlightStage::ObjectGroupChoice {
                kind: ObjectGroupChoiceKind::CostPayment,
                source: Some(_),
                ..
            }
        )
        && engine
            .idempotency
            .get(&(cursor.meta.actor, cursor.meta.command_id))
            .is_some_and(|stored| matches!(stored.command, MagicCommand::DeclareAttackers { .. }))
}

pub(super) fn pending(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .is_some_and(|cursor| is_pending(engine, cursor))
}

pub(super) fn validate(engine: &MagicEngine, cursor: &InFlightAction) -> Result<(), EngineFault> {
    let stored = engine
        .idempotency
        .get(&(cursor.meta.actor, cursor.meta.command_id))
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let MagicCommand::DeclareAttackers { attackers, .. } = &stored.command else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    let Some(expected) = next_choice(engine, attackers)? else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    if !is_pending(engine, cursor)
        || cursor.decision_player != cursor.meta.player
        || !matches!(&cursor.stage, InFlightStage::ObjectGroupChoice {
            source, kind, minimum, maximum, ordered, candidates }
            if *source == expected.source && *kind == expected.kind && *minimum == expected.minimum
                && *maximum == expected.maximum && *ordered == expected.ordered && *candidates == expected.candidates)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseObjectGroup {
        decision_id,
        decision_revision,
        ref objects,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let (key, stored) = match engine.stored_resume(meta, &command) {
        Ok(value) => value,
        Err(outcome) => return *outcome,
    };
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let origin_meta = stored.meta;
    let origin_command = stored.command.clone();
    let Some(cursor) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    if validate(engine, cursor).is_err()
        || !cursor.matches_resume_meta(meta)
        || cursor.decision_player != meta.player
        || cursor.decision != decision_id
        || cursor.decision_revision != decision_revision
        || cursor.validate_fence_in(engine).is_err()
        || objects.len() > 1
        || !matches!(&cursor.stage, InFlightStage::ObjectGroupChoice { candidates, .. }
            if objects.iter().all(|object| candidates.contains(object)))
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let mut cursor = engine.in_flight.take().expect("validated enlist choice");
    if let Err(error) = cursor.select_object_group(objects.clone()) {
        engine.in_flight = Some(cursor);
        return faulted(error);
    }
    engine.in_flight = Some(cursor);
    let outcome = engine.execute(origin_meta, &origin_command);
    engine.record_resumed_outcome(key, meta, command, outcome)
}

pub(super) fn append(
    engine: &MagicEngine,
    attackers: &[ObjectId],
    mutations: &mut Vec<MagicEventKind>,
    observed: &mut Vec<super::triggers::ObservedTrigger>,
) -> Result<(), EngineFault> {
    if next_choice(engine, attackers)?.is_some() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    for ((source, ability), row) in instances(engine, attackers)?
        .into_iter()
        .zip(selections(engine))
    {
        let Some(object) = row.objects.first() else {
            continue;
        };
        let Some(ObjectRole::Permanent(before)) =
            engine.state.objects().get(*object).map(|state| &state.role)
        else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        let mut after = before.clone();
        after.set_tapped(true, engine.state.next_timestamp);
        mutations.push(MagicEventKind::PermanentChanged {
            object: *object,
            before: before.clone(),
            after,
            tapped_by: engine.controller(source),
        });
        // Rule 702.154c.
        if engine.pack.watches_object_acts() {
            mutations.push(MagicEventKind::KeywordActionPerformed {
                game: engine.state.active_game_id(),
                player: engine
                    .controller(source)
                    .ok_or(EngineFault::Characteristics)?,
                action: PerformedKeywordAction::Enlist,
                amount: 0,
                object: Some(source),
                other: Some(*object),
            });
        }
        observed.push(super::triggers::ObservedTrigger {
            address: engine.state.active_flow_address(),
            ability,
            source: ObjectReference::Live(source),
            controller: engine
                .controller(source)
                .ok_or(EngineFault::Characteristics)?,
            caused_by: engine.state.next_event,
            captured: vec![TypedValue::Object(ObjectReference::Live(*object))],
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "enlist_attack_tests.rs"]
pub(crate) mod tests;
