//! Allocate one frozen total to a bounded set of untargeted creatures.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::MAXIMUM_BOUNDED_ITEMS;

use super::Step;
use crate::game::command::{faulted, rejected};
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingTargetGroup,
    Target, TargetSelection,
};
use crate::state::{
    CauseRef, CounterDistributionInstruction, EvaluationRequest, ProgramEvaluation, StackChoices,
    TargetRef,
};

const GROUP: u32 = 0;

fn instruction(cursor: &InFlightAction) -> Option<&CounterDistributionInstruction> {
    let EvaluationRequest::CounterDistribution(request) =
        cursor.evaluation.as_ref()?.requests.front()?
    else {
        return None;
    };
    Some(request)
}

pub(in crate::game) fn pending(cursor: &InFlightAction) -> bool {
    instruction(cursor).is_some()
}

pub(in crate::game) fn total(cursor: &InFlightAction) -> Option<(u32, i64)> {
    instruction(cursor).map(|request| (GROUP, request.total))
}

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    super::request_prefix::rebuild_counter_distribution(engine, object, chooser)
}

pub(in crate::game) fn public(engine: &MagicEngine, cursor: &InFlightAction) -> bool {
    pending(cursor)
        && cursor.evaluation.as_ref().is_some_and(|retained| {
            rebuild(engine, cursor.subject.object(), cursor.decision_player)
                .is_ok_and(|fresh| super::same_pending(engine, &fresh, retained))
        })
}

pub(super) fn group(
    engine: &MagicEngine,
    request: &CounterDistributionInstruction,
) -> Result<Option<PendingTargetGroup>, EngineFault> {
    if request.total < 0
        || request.candidates.len() > usize::from(MAXIMUM_BOUNDED_ITEMS)
        || !engine.active_game().players.contains_key(&request.chooser)
        || request
            .candidates
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
            .len()
            != request.candidates.len()
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let maximum = request
        .total
        .min(i64::try_from(request.candidates.len()).expect("bounded candidates"));
    if maximum == 0 {
        return Ok(None);
    }
    Ok(Some(PendingTargetGroup {
        id: GROUP,
        minimum: 0,
        maximum: u32::try_from(maximum).expect("bounded candidate maximum"),
        ordered: false,
        allow_repeated: false,
        legal_targets: request
            .candidates
            .iter()
            .copied()
            .map(Target::Object)
            .collect(),
        candidate_partitions: Vec::new(),
        relations: Vec::new(),
    }))
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: &CounterDistributionInstruction,
) -> Result<(), EngineFault> {
    let expected = group(engine, request)?.ok_or(EngineFault::InvalidInFlightChoices)?;
    if cursor.decision_player != request.chooser
        || !matches!(&cursor.stage, InFlightStage::Targets { groups, choices }
            if MagicEngine::target_groups_match(groups, &[expected]) && *choices == StackChoices::default())
        || !public(engine, cursor)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: &CounterDistributionInstruction,
) -> Result<Step, EngineFault> {
    let decision = if let Some(group) = group(view, request)? {
        Some((
            request.chooser,
            InFlightStage::Targets {
                groups: vec![group],
                choices: StackChoices::default(),
            },
        ))
    } else {
        evaluation.requests.pop_front();
        None
    };
    let (state, initial, events) =
        super::stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
    Ok(Step {
        state,
        initial,
        events,
        decision,
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(in crate::game) fn resume_pending(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    selections: Option<&[TargetSelection]>,
) -> Option<MagicOutcome> {
    let cursor = engine.in_flight.as_ref()?;
    let request = instruction(cursor)?;
    let Some([selection]) = selections else {
        return Some(rejected(CommandRejection::IllegalTargetDecision));
    };
    let mut plan = super::resolution_prefix(engine, cursor.subject.object());
    let changes = match allocations(request, selection) {
        Ok(changes) => changes,
        Err(error) => return Some(rejected(error)),
    };
    let result = super::super::source_counter::plan_target_batch(
        engine.rules_query(),
        changes
            .iter()
            .map(|(object, share)| Ok((object, request.counter, *share))),
        &mut plan.before,
    );
    if let Err(error) = result {
        return Some(faulted(error));
    }
    let object = cursor.subject.object();
    let mut evaluation = cursor.evaluation.clone().expect("distribution evaluation");
    evaluation.requests.pop_front();
    Some(super::run(
        engine,
        meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(plan)),
    ))
}

fn allocations(
    request: &CounterDistributionInstruction,
    selection: &TargetSelection,
) -> Result<Vec<(TargetRef, i64)>, CommandRejection> {
    let illegal = CommandRejection::IllegalTargetDecision;
    if selection.group_id != GROUP || selection.targets.len() != selection.divisions.len() {
        return Err(illegal);
    }
    if selection.targets.is_empty() {
        // The printed “any number” permits zero, even with a positive total.
        return Ok(Vec::new());
    }
    if selection.targets.len() > request.candidates.len() {
        return Err(illegal);
    }
    let eligible = request.candidates.iter().copied().collect::<BTreeSet<_>>();
    let mut seen = BTreeSet::new();
    let mut total = 0i64;
    let allocations = selection
        .targets
        .iter()
        .zip(&selection.divisions)
        .map(|(target, share)| {
            let Target::Object(object) = target else {
                return Err(illegal);
            };
            if *share <= 0 || !eligible.contains(object) || !seen.insert(*object) {
                return Err(illegal);
            }
            total = total.checked_add(*share).ok_or(illegal)?;
            Ok((TargetRef::Object(*object), *share))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if total != request.total {
        return Err(illegal);
    }
    Ok(allocations)
}

pub(super) fn refresh_after_departure(
    engine: &MagicEngine,
    stack: ObjectId,
    retained: &CounterDistributionInstruction,
) -> Result<ProgramEvaluation, EngineFault> {
    let evaluation = rebuild(engine, stack, retained.chooser)?;
    let Some(EvaluationRequest::CounterDistribution(request)) = evaluation.requests.front() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    // A departure can change eligibility, but never resamples the allocated amount.
    if request.total != retained.total || request.counter != retained.counter {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(evaluation)
}
