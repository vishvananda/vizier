//! Optional exert choices belong to attacker declaration, before priority.
use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ObjectGroupChoiceKind,
};
use crate::state::{MagicEventKind, ObjectReference};
use vizier_content_magic::{AbilityDefinition, TriggerEventKind};
use vizier_core::{ObjectId, PlayerId};

fn definitions(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<Vec<AbilityDefinition>, EngineFault> {
    Ok(engine
        .current_characteristics(object)
        .map_err(|_| EngineFault::Characteristics)?
        .abilities
        .iter()
        .filter_map(|id| engine.pack.catalog().ability(*id))
        .filter(|ability| {
            ability
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.event == TriggerEventKind::ExertedAsAttacker)
        })
        .cloned()
        .collect())
}

/// Whether a rule permits exerting the attacker, with no ability of its own
/// on the exert (rule 701.43a).
fn permitted(engine: &MagicEngine, object: ObjectId) -> Result<bool, EngineFault> {
    Ok(engine
        .static_restrictions(object)
        .ok_or(EngineFault::Characteristics)?
        .iter()
        .any(|restriction| {
            matches!(
                restriction,
                vizier_content_magic::StaticRestriction::Prohibition {
                    act: vizier_rules::ProhibitedAct::MayExert,
                    ..
                }
            )
        }))
}

fn choice(
    engine: &MagicEngine,
    attackers: &[ObjectId],
) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    let mut candidates = Vec::new();
    for object in attackers {
        if !definitions(engine, *object)?.is_empty() || permitted(engine, *object)? {
            candidates.push(*object);
        }
    }
    Ok(ObjectGroupChoiceSpec {
        source: None,
        kind: ObjectGroupChoiceKind::CostPayment,
        minimum: 0,
        maximum: u32::try_from(candidates.len()).map_err(|_| EngineFault::ProgramEvaluation)?,
        ordered: false,
        candidates,
    })
}

pub(super) fn selected(engine: &MagicEngine) -> Option<Vec<ObjectId>> {
    engine
        .in_flight
        .as_ref()?
        .object_group_selections
        .iter()
        .find(|row| {
            row.choice.kind == ObjectGroupChoiceKind::CostPayment && row.choice.source.is_none()
        })
        .map(|row| row.objects.clone())
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    attackers: &[ObjectId],
) -> Option<MagicOutcome> {
    if selected(engine).is_some() {
        return None;
    }
    let choice = match choice(engine, attackers) {
        Ok(value) => value,
        Err(error) => return Some(faulted(error)),
    };
    if choice.candidates.is_empty() {
        return None;
    }
    let cursor = match InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        meta.player,
        InFlightSubject::TurnBoundary,
        choice,
    ) {
        Ok(value) => value,
        Err(error) => return Some(faulted(error)),
    };
    engine.in_flight = Some(cursor);
    Some(MagicOutcome::SuspendedObjectGroup(
        engine
            .pending_object_group_decision()
            .expect("stored exert choice"),
    ))
}

pub(super) fn pending(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .is_some_and(|cursor| is_pending(engine, cursor))
}

pub(super) fn is_pending(engine: &MagicEngine, cursor: &InFlightAction) -> bool {
    cursor.subject == InFlightSubject::TurnBoundary
        && matches!(
            cursor.stage,
            InFlightStage::ObjectGroupChoice {
                kind: ObjectGroupChoiceKind::CostPayment,
                source: None,
                ..
            }
        )
        && engine
            .idempotency
            .get(&(cursor.meta.actor, cursor.meta.command_id))
            .is_some_and(|stored| matches!(stored.command, MagicCommand::DeclareAttackers { .. }))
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
    let MagicCommand::DeclareAttackers {
        ref attackers,
        defender,
        ref bands,
        ref attacker_defenders,
    } = origin_command
    else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let expected = match choice(engine, attackers) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let Some(cursor) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    if !matches_choice(cursor, &expected)
        || !cursor.matches_resume_meta(meta)
        || cursor.decision_player != meta.player
        || cursor.decision != decision_id
        || cursor.decision_revision != decision_revision
        || cursor.validate_fence_in(engine).is_err()
        || objects.iter().enumerate().any(|(index, object)| {
            !expected.candidates.contains(object) || objects[..index].contains(object)
        })
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let mut cursor = engine.in_flight.take().expect("validated exert decision");
    if let Err(error) = cursor.select_object_group(objects.clone()) {
        engine.in_flight = Some(cursor);
        return faulted(error);
    }
    engine.in_flight = Some(cursor);
    let outcome =
        engine.declare_attackers(origin_meta, attackers, defender, bands, attacker_defenders);
    engine.record_resumed_outcome(key, meta, command, outcome)
}

pub(super) fn append(
    engine: &MagicEngine,
    player: PlayerId,
    defender: PlayerId,
    mutations: &mut Vec<MagicEventKind>,
    observed: &mut Vec<super::triggers::ObservedTrigger>,
) -> Result<(), EngineFault> {
    for object in selected(engine).unwrap_or_default() {
        super::exert::plan(engine.rules_query(), object, player, mutations)?;
        for ability in definitions(engine, object)? {
            let captured = ability
                .trigger
                .as_ref()
                .ok_or(EngineFault::TriggerConditionProgramUnhandled)?
                .captures
                .iter()
                .map(|capture| match capture {
                    vizier_content_magic::TriggerCapture::DefendingPlayer => {
                        Ok(crate::state::TypedValue::Player(defender))
                    }
                    _ => Err(EngineFault::TriggerConditionProgramUnhandled),
                })
                .collect::<Result<Vec<_>, _>>()?;
            observed.push(super::triggers::ObservedTrigger {
                address: engine.state.active_flow_address(),
                ability,
                source: ObjectReference::Live(object),
                controller: player,
                caused_by: engine.state.next_event,
                captured,
            });
        }
    }
    Ok(())
}

fn matches_choice(cursor: &InFlightAction, expected: &ObjectGroupChoiceSpec) -> bool {
    matches!(&cursor.stage, InFlightStage::ObjectGroupChoice { source, kind, minimum, maximum, ordered, candidates }
        if *source == expected.source && *kind == expected.kind && *minimum == expected.minimum
            && *maximum == expected.maximum && *ordered == expected.ordered && *candidates == expected.candidates)
}

pub(super) fn validate(engine: &MagicEngine, cursor: &InFlightAction) -> Result<(), EngineFault> {
    let stored = engine
        .idempotency
        .get(&(cursor.meta.actor, cursor.meta.command_id))
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let MagicCommand::DeclareAttackers { attackers, .. } = &stored.command else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    if !is_pending(engine, cursor)
        || cursor.decision_player != cursor.meta.player
        || !matches_choice(cursor, &choice(engine, attackers)?)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}
