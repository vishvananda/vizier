//! Re-plan the original creation after the creator answers. A selected
//! populate object, reward card or set of copy destinations is retained
//! in the fenced proposal, never taken from the replacement command.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{
    BoundaryPlan, EngineFault, InFlightAction, InFlightStage, InFlightSubject, MagicCommandMeta,
    MagicEngine, MagicOutcome, ObjectId, PlayerId, ProgramEvaluation, attacking_copy, context,
    discard, faulted, populate,
};
use crate::game::in_flight::RuleReplacementProposal;
use crate::game::{Target, TargetSelection, counted_replacement, life_replacement};
use crate::state::EvaluationRequest;

pub(super) fn pause(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    plan: &BoundaryPlan,
    input: Option<ObjectId>,
    groups: &[(u32, Option<ObjectId>)],
) -> Option<MagicOutcome> {
    match counted_replacement::evaluated_creation(engine, plan, input, groups) {
        Err(error) => Some(faulted(error)),
        Ok(None) => None,
        Ok(Some(order)) => Some(life_replacement::suspend(
            engine,
            meta,
            order.proposal,
            order.options,
        )),
    }
}

pub(in crate::game) fn active(cursor: &InFlightAction) -> bool {
    matches!(
        cursor.subject,
        InFlightSubject::ResolutionAbility(_) | InFlightSubject::ResolutionSpell(_)
    ) && matches!(
        cursor.stage,
        InFlightStage::ReplacementChoice {
            proposal: RuleReplacementProposal::TokenCreation { .. },
            ..
        }
    )
}

fn targets(
    engine: &MagicEngine,
    request: &crate::state::AttackingCopyInstruction,
    groups: &[(u32, Option<ObjectId>)],
) -> Result<Vec<TargetSelection>, EngineFault> {
    let mut expected = attacking_copy::groups(engine, request)?;
    let mut result = Vec::new();
    for &(group_id, target) in groups {
        let index = expected
            .iter()
            .position(|group| group.id == group_id)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        let target = target.map_or(Target::Player(PlayerId(group_id)), Target::Object);
        if !expected.remove(index).legal_targets.contains(&target) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        result.push(TargetSelection {
            group_id,
            targets: vec![target],
            divisions: Vec::new(),
        });
    }
    for group in expected {
        result.push(TargetSelection {
            group_id: group.id,
            targets: Vec::new(),
            divisions: Vec::new(),
        });
    }
    Ok(result)
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    evaluation: &ProgramEvaluation,
) -> Result<(), EngineFault> {
    let invalid = EngineFault::InvalidInFlightChoices;
    let InFlightStage::ReplacementChoice {
        proposal:
            RuleReplacementProposal::TokenCreation {
                player,
                input,
                groups,
                ..
            },
        ..
    } = &cursor.stage
    else {
        return Err(invalid);
    };
    if let Some(EvaluationRequest::Populate(request)) = evaluation.requests.front() {
        populate::validate_instruction(engine, *request)?;
        let token = input.ok_or(invalid)?;
        if !groups.is_empty()
            || *player != request.controller
            || !populate::candidates(engine, *player)?.contains(&token)
        {
            return Err(invalid);
        }
    } else if let Some(EvaluationRequest::Discard(request)) = evaluation.requests.front() {
        let card = input.ok_or(invalid)?;
        let (cards, count) = discard::candidates(engine, *request, &[])?;
        if !groups.is_empty()
            || *player != request.chooser
            || !super::recruit::pending(engine)
            || count != 1
            || !cards.contains(&card)
        {
            return Err(invalid);
        }
    } else if let Some(EvaluationRequest::AttackingCopies(request)) = evaluation.requests.front() {
        if input.is_some() || *player != request.controller || groups.is_empty() {
            return Err(invalid);
        }
        targets(engine, request, groups)?;
    } else if !evaluation.requests.is_empty() || input.is_some() || !groups.is_empty() {
        return Err(invalid);
    }
    Ok(())
}

pub(in crate::game) fn resume(engine: &mut MagicEngine, meta: MagicCommandMeta) -> MagicOutcome {
    let Some(mut cursor) = engine.in_flight.clone() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let object = cursor.subject.object();
    let Some(evaluation) = cursor.evaluation.clone() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let InFlightStage::ReplacementChoice {
        proposal: RuleReplacementProposal::TokenCreation { input, groups, .. },
        ..
    } = &cursor.stage
    else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if let Err(error) = validate(engine, &cursor, &evaluation) {
        return faulted(error);
    }
    if let Some(token) = *input {
        if matches!(
            evaluation.requests.front(),
            Some(EvaluationRequest::Populate(_))
        ) {
            return populate::resume(engine, meta, object, token, &cursor);
        }
        return discard::resume(engine, meta, object, token, &[], &mut cursor);
    }
    if let Some(EvaluationRequest::AttackingCopies(request)) = evaluation.requests.front() {
        return match targets(engine, request, groups) {
            Ok(selected) => attacking_copy::resume(engine, meta, &cursor, &selected),
            Err(error) => faulted(error),
        };
    }
    super::run(engine, meta, object, evaluation, None)
}

/// The pinned program determines the request again in the recipient arena.
pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    remaining: i64,
    card: bool,
    groups: bool,
    remaining_work: Option<u64>,
) -> Result<ProgramEvaluation, EngineFault> {
    if remaining > 0 {
        super::rebuild_populate_prefix(engine, object, player, remaining)
    } else if card {
        super::rebuild_discard_prefix(engine, object, player)
    } else if groups {
        attacking_copy::rebuild(engine, object)
    } else {
        use crate::game::evaluator::EvaluationContinuationExt as _;
        let invalid = EngineFault::InvalidInFlightCursor;
        let remaining = remaining_work.ok_or(invalid)?;
        let context = context::Context::load(engine.rules_query(), object)?;
        let mut evaluation = context.new_evaluation(engine.rules_query())?;
        let (program, _) = engine
            .pack
            .verified_program(evaluation.program)
            .ok_or(invalid)?;
        let mut allowance = 16_384_u64;
        // The graph already contains any earlier mutations. Interpret only
        // the reads and receipt-free proposals before the held creation.
        while evaluation.continuation.state.remaining_work != remaining {
            let operation = evaluation
                .continuation
                .next_instruction(program)
                .map_err(|_| invalid)?;
            if !super::read_only_operation(operation)
                && !super::committed_prefix_operation(operation)
                && !matches!(
                    operation,
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::Draw,
                        ..
                    }
                )
            {
                return Err(invalid);
            }
            let work = evaluation
                .continuation
                .next_operation_work(engine.pack.ruleset(), program)
                .map_err(|_| invalid)?;
            let before = evaluation.continuation.state.remaining_work;
            if work == 0
                || before
                    .checked_sub(work)
                    .is_none_or(|after| after < remaining)
            {
                return Err(invalid);
            }
            allowance = allowance.checked_sub(work).ok_or(invalid)?;
            let chunk = context.resume(engine.rules_query(), object, &mut evaluation, work)?;
            if chunk.complete
                || chunk.fizzled
                || evaluation.continuation.state.remaining_work >= before
            {
                return Err(invalid);
            }
        }
        Ok(evaluation)
    }
}
