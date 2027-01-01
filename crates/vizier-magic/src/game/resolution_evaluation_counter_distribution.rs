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

use crate::game::evaluator::{CoreActionEffect, ProgramEffect};
use crate::state::{CardSubstrate, CounterKindId, ObjectReference};
use std::collections::VecDeque;

const GROUP: u32 = 0;

/// Freeze the distinct counter kinds after the token creation commits.
/// No holder is chosen or targeted. Each public group identifies one kind.
pub(super) fn copied_requests(
    engine: &MagicEngine,
    source: ObjectId,
    effects: &[ProgramEffect],
) -> Result<Option<VecDeque<EvaluationRequest>>, EngineFault> {
    let [
        ProgramEffect::CoreAction(CoreActionEffect::DistributeCopiedCounterKinds {
            chooser,
            holders,
            recipients,
        }),
    ] = effects
    else {
        return Ok(None);
    };
    let query = engine.rules_query();
    let mut kinds = BTreeSet::new();
    for holder in holders {
        let object = query
            .object(*holder)
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        kinds.extend(
            object
                .counters
                .iter()
                .filter_map(|(kind, amount)| (amount.get() > 0).then_some(*kind)),
        );
    }
    let mut requests = VecDeque::new();
    if recipients.is_empty() || kinds.is_empty() {
        return Ok(Some(requests));
    }
    // The receipt must name the tokens of this spell, including any extra
    // tokens created by a replacement. It cannot offer a preexisting token.
    let battlefield = query.location(crate::state::ZoneKind::Battlefield, None);
    if recipients.iter().any(|id| {
        !query.object(*id).is_some_and(|row| {
            row.location == battlefield
                && row.representation.card_like().is_some_and(|card| {
                    matches!(&card.substrate, CardSubstrate::Token { created_by, .. }
                        if *created_by == ObjectReference::Live(source))
                })
        })
    }) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    for counter in kinds {
        requests.push_back(EvaluationRequest::CounterDistribution(
            CounterDistributionInstruction {
                chooser: *chooser,
                counter,
                total: 1,
                candidates: recipients.clone(),
            },
        ));
    }
    Ok(Some(requests))
}

fn copied(engine: &MagicEngine, evaluation: &ProgramEvaluation) -> bool {
    engine
        .pack
        .catalog()
        .program(evaluation.program)
        .is_some_and(|program| {
            program
                .required_capabilities
                .contains(&vizier_rules::Capability::CoreAction(
                    vizier_rules::ActionKind::DistributeCopiedCounterKinds,
                ))
        })
}

/// The ordinary allocation uses group zero. These groups all require
/// exactly one answer and are labelled with their counter kind.
pub(in crate::game) fn kind(cursor: &InFlightAction, group: u32) -> Option<CounterKindId> {
    if group == GROUP {
        return None;
    }
    cursor
        .evaluation
        .as_ref()?
        .requests
        .iter()
        .find_map(|request| {
            if let EvaluationRequest::CounterDistribution(request) = request
                && request.counter.0 == group
            {
                return Some(request.counter);
            }
            None
        })
}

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
    if matches!(&cursor.stage, InFlightStage::Targets { groups, .. }
        if groups.first().is_some_and(|group| group.id != GROUP))
    {
        return None;
    }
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

fn groups(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    first: &CounterDistributionInstruction,
) -> Result<Vec<PendingTargetGroup>, EngineFault> {
    if !copied(engine, evaluation) {
        return Ok(group(engine, first)?.into_iter().collect());
    }
    let mut groups = Vec::new();
    let mut previous = GROUP;
    for request in &evaluation.requests {
        let EvaluationRequest::CounterDistribution(request) = request else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        if request.counter.0 <= previous
            || request.total != 1
            || request.chooser != first.chooser
            || request.candidates != first.candidates
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let mut next = group(engine, request)?.ok_or(EngineFault::InvalidInFlightChoices)?;
        next.minimum = 1;
        next.id = request.counter.0;
        previous = next.id;
        groups.push(next);
    }
    Ok(groups)
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: &CounterDistributionInstruction,
) -> Result<(), EngineFault> {
    let retained = cursor
        .evaluation
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let expected = groups(engine, retained, request)?;
    if cursor.decision_player != request.chooser
        || !matches!(&cursor.stage, InFlightStage::Targets { groups, choices }
            if !expected.is_empty() && MagicEngine::target_groups_match(groups, &expected) && *choices == StackChoices::default())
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
    let groups = groups(view, evaluation, request)?;
    let decision = if groups.is_empty() {
        evaluation.requests.pop_front();
        None
    } else {
        Some((
            request.chooser,
            InFlightStage::Targets {
                groups,
                choices: StackChoices::default(),
            },
        ))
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
    let mut evaluation = cursor.evaluation.clone()?;
    let changes = if copied(engine, &evaluation) {
        let Some(changes) =
            copied_allocations(&evaluation.requests, selections.unwrap_or_default())
        else {
            return Some(rejected(CommandRejection::IllegalTargetDecision));
        };
        evaluation.requests.clear();
        changes
    } else {
        let Some([selection]) = selections else {
            return Some(rejected(CommandRejection::IllegalTargetDecision));
        };
        evaluation.requests.pop_front();
        match allocations(request, selection) {
            Ok(changes) => changes
                .into_iter()
                .map(|(object, share)| (object, request.counter, share))
                .collect(),
            Err(error) => return Some(rejected(error)),
        }
    };
    let mut plan = super::resolution_prefix(engine, cursor.subject.object());
    let result = super::super::source_counter::plan_target_batch(
        engine.rules_query(),
        changes
            .iter()
            .map(|(object, kind, share)| Ok((object, *kind, *share))),
        &mut plan.before,
    );
    if let Err(error) = result {
        return Some(faulted(error));
    }
    let object = cursor.subject.object();
    Some(super::run(
        engine,
        meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(plan)),
    ))
}

/// Validate the whole answer before planning any changes. The same token
/// may receive several distinct kinds, each exactly once.
fn copied_allocations(
    requests: &VecDeque<EvaluationRequest>,
    answers: &[TargetSelection],
) -> Option<Vec<(TargetRef, CounterKindId, i64)>> {
    if requests.len() != answers.len() {
        return None;
    }
    requests
        .iter()
        .zip(answers)
        .map(|(request, answer)| {
            let EvaluationRequest::CounterDistribution(request) = request else {
                return None;
            };
            let [Target::Object(recipient)] = answer.targets.as_slice() else {
                return None;
            };
            (answer.group_id == request.counter.0
                && answer.divisions.is_empty()
                && request.candidates.contains(recipient))
            .then_some((TargetRef::Object(*recipient), request.counter, 1))
        })
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copied_kinds_require_one_eligible_answer_per_kind() {
        let a = ObjectId::from_parts(1, 1);
        let b = ObjectId::from_parts(2, 1);
        let requests = [1, 3]
            .into_iter()
            .map(|kind| {
                EvaluationRequest::CounterDistribution(CounterDistributionInstruction {
                    chooser: PlayerId(1),
                    counter: CounterKindId(kind),
                    total: 1,
                    candidates: vec![a, b],
                })
            })
            .collect();
        let answer = |group_id, id| TargetSelection {
            group_id,
            targets: vec![Target::Object(id)],
            divisions: Vec::new(),
        };
        for other in [a, b] {
            let choices = [answer(1, a), answer(3, other)];
            assert_eq!(
                copied_allocations(&requests, &choices).unwrap(),
                vec![
                    (TargetRef::Object(a), CounterKindId(1), 1),
                    (TargetRef::Object(other), CounterKindId(3), 1),
                ]
            );
        }
        assert!(copied_allocations(&requests, &[answer(1, a)]).is_none());
        for mut bad in [answer(1, b), answer(3, ObjectId::from_parts(3, 1))] {
            assert!(copied_allocations(&requests, &[answer(1, a), bad.clone()]).is_none());
            bad.targets.clear();
            assert!(copied_allocations(&requests, &[answer(1, a), bad]).is_none());
        }
        let mut divided = answer(3, a);
        divided.divisions.push(1);
        assert!(copied_allocations(&requests, &[answer(1, a), divided]).is_none());
    }
}
