use vizier_core::{ObjectId, PlayerId};

use super::command::{BoundaryPlan, faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec};
use super::resolve::{start_resolving, stop_resolving};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ObjectGroupChoiceKind,
};
use crate::state::{
    ObjectReference, ObjectRole, RegionPlacement, RulesSource, StackAbilityState,
    ZoneChangeRequest, ZoneKind, ZoneMoveReason,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SacrificeInstruction {
    player: PlayerId,
    candidates: Vec<ObjectId>,
    count: usize,
}

pub(super) fn instruction(
    engine: &MagicEngine,
    ability: &StackAbilityState,
) -> Result<Option<SacrificeInstruction>, EngineFault> {
    super::annihilator::instruction(engine, ability)
}

pub(super) fn begin_sacrifice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    instruction: SacrificeInstruction,
) -> MagicOutcome {
    if instruction.count == 0 || instruction.candidates.len() <= instruction.count {
        let selected = instruction
            .candidates
            .iter()
            .take(instruction.count)
            .copied()
            .collect();
        return finish_sacrifice(engine, meta, object, &instruction, selected);
    }
    let Ok(exact) = u32::try_from(instruction.count) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let player = instruction.player;
    let choice = ObjectGroupChoiceSpec {
        source: None,
        kind: ObjectGroupChoiceKind::SacrificePermanents,
        minimum: exact,
        maximum: exact,
        ordered: false,
        candidates: instruction.candidates,
    };
    let in_flight = match InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        player,
        InFlightSubject::ResolutionAbility(object),
        choice,
    ) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    engine.in_flight = Some(in_flight);
    MagicOutcome::SuspendedObjectGroup(
        engine
            .pending_object_group_decision()
            .expect("stored forced-sacrifice decision projects"),
    )
}

pub(super) fn current_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<ObjectGroupChoiceSpec> {
    let ability = engine.state.objects().get(object).and_then(|state| {
        let ObjectRole::StackAbility(ability) = &state.role else {
            return None;
        };
        Some(ability)
    })?;
    choice_for_instruction(instruction(engine, ability).ok()??)
}

fn choice_for_instruction(instruction: SacrificeInstruction) -> Option<ObjectGroupChoiceSpec> {
    let exact = u32::try_from(instruction.count).ok()?;
    (instruction.candidates.len() > instruction.count).then_some(ObjectGroupChoiceSpec {
        source: None,
        kind: ObjectGroupChoiceKind::SacrificePermanents,
        minimum: exact,
        maximum: exact,
        ordered: false,
        candidates: instruction.candidates,
    })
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
    let (key, _) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(in_flight) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let InFlightSubject::ResolutionAbility(object) = in_flight.subject else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let instruction = engine
        .state
        .objects()
        .get(object)
        .and_then(|state| match &state.role {
            ObjectRole::StackAbility(ability) => instruction(engine, ability).ok().flatten(),
            _ => None,
        });
    let Some(instruction) = instruction else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let Some(expected) = choice_for_instruction(instruction.clone()) else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let stage_matches = matches!(
        &in_flight.stage,
        InFlightStage::ObjectGroupChoice {
            source,
            kind,
            minimum,
            maximum,
            ordered,
            candidates,
        } if *source == expected.source
            && *kind == expected.kind
            && *minimum == expected.minimum
            && *maximum == expected.maximum
            && *ordered == expected.ordered
            && *candidates == expected.candidates
    );
    if !stage_matches
        || !in_flight.matches_resume_meta(meta)
        || in_flight.decision_player != meta.player
        || in_flight.decision != decision_id
        || in_flight.decision_revision != decision_revision
        || in_flight.validate_fence_in(engine).is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let mut cursor = engine
        .in_flight
        .take()
        .expect("validated forced-sacrifice choice");
    if let Err(error) = cursor.select_object_group(objects.clone()) {
        engine.in_flight = Some(cursor);
        return faulted(error);
    }
    let outcome = finish_sacrifice(engine, meta, object, &instruction, objects.clone());
    if !matches!(outcome, MagicOutcome::Committed(_)) {
        engine.in_flight = Some(cursor);
    }
    engine.record_resumed_outcome(key, meta, command, outcome)
}

fn finish_sacrifice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    instruction: &SacrificeInstruction,
    selected: Vec<ObjectId>,
) -> MagicOutcome {
    let required = instruction.candidates.len().min(instruction.count);
    if selected.len() != required
        || selected
            .iter()
            .any(|object| !instruction.candidates.contains(object))
    {
        return faulted(EngineFault::InvalidInFlightChoices);
    }
    let requests = match selected
        .into_iter()
        .map(|permanent| sacrifice_request(engine, permanent))
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(requests) => requests,
        Err(error) => return faulted(error),
    };
    commit_resolution(engine, meta, object, requests)
}

fn commit_resolution(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    sacrifices: Vec<ZoneChangeRequest>,
) -> MagicOutcome {
    let mut plan = BoundaryPlan {
        before: vec![start_resolving(engine, object)],
        ..Default::default()
    };
    if !sacrifices.is_empty() {
        plan.zone_change_batches.push(sacrifices);
    }
    plan.zone_change_batches
        .push(vec![ZoneChangeRequest::retire(object)]);
    let source = RulesSource::Object(ObjectReference::Live(object));
    plan.after.push(stop_resolving(engine, object));
    engine.commit_with_state_based_plan(meta, source, plan, engine.priority_starter())
}

pub(super) fn sacrifice_request(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<ZoneChangeRequest, EngineFault> {
    let owner = engine.owner(object).ok_or(EngineFault::CreatureOwner)?;
    Ok(ZoneChangeRequest::move_to(
        object,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Graveyard, Some(owner)),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    )
    .with_reason(ZoneMoveReason::Sacrifice))
}

impl SacrificeInstruction {
    pub(super) fn mandatory(player: PlayerId, candidates: Vec<ObjectId>, count: u16) -> Self {
        Self {
            player,
            candidates,
            count: usize::from(count),
        }
    }
}
