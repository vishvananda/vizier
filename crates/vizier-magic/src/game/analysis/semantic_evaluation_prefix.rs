//! Admit only evaluator prefixes a recipient root can replay without effects.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::MagicEngine;
use crate::state::{DecisionValue, EvaluationValue, ProgramEvaluation};
use vizier_core::PlayerId;
use vizier_rules::Operation;

pub(super) fn replayable_prefix(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    terminal: fn(&Operation) -> bool,
) -> bool {
    let Some((program, _)) = engine.pack.verified_program(evaluation.program) else {
        return false;
    };
    let cursor = &evaluation.continuation.cursor;
    let Ok(next) = usize::try_from(cursor.root_next) else {
        return false;
    };
    !cursor.complete
        && cursor.frames.is_empty()
        && next > 0
        && program.operations.get(next - 1).is_some_and(terminal)
        && program.operations[..next - 1]
            .iter()
            .all(crate::game::resolution_evaluation::read_only_operation)
}

/// Extract prior same-chooser answers and classify a scalar branch prefix.
/// A committed prefix also requires exact production reevaluation on export.
pub(super) fn scalar_prefix(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    chooser: PlayerId,
) -> Option<(Vec<DecisionValue>, bool)> {
    let (program, _) = engine.pack.verified_program(evaluation.program)?;
    let cursor = &evaluation.continuation.cursor;
    let next = usize::try_from(cursor.root_next).ok()?;
    if cursor.complete || next == 0 {
        return None;
    }
    let operations = scalar_operations(program, evaluation)?;
    let Operation::Choose { player, .. } = operations.last()? else {
        return None;
    };
    let values = &evaluation.continuation.registers.values;
    if values.get(usize::from(player.index)) != Some(&Some(EvaluationValue::Player(chooser))) {
        return None;
    }
    let mut prior = Vec::new();
    let mut committed = false;
    for operation in &operations[..operations.len() - 1] {
        if let Operation::Choose {
            out,
            player,
            options,
            kind,
            maximum: 1,
            ..
        } = operation
            && values.get(usize::from(player.index))
                == Some(&Some(EvaluationValue::Player(chooser)))
        {
            let domain = match values.get(usize::from(options.index))? {
                Some(EvaluationValue::DecisionOptions(domain)) => *domain,
                Some(EvaluationValue::CounterKindOptions(Some(_))) => {
                    vizier_rules::ScalarChoiceKind::CounterKind
                }
                Some(
                    EvaluationValue::CounterKindOptions(None)
                    | EvaluationValue::PendingChoice(_)
                    | EvaluationValue::CounterKind(_)
                    | EvaluationValue::Int(_)
                    | EvaluationValue::Bool(_)
                    | EvaluationValue::CardName(_)
                    | EvaluationValue::Color(_)
                    | EvaluationValue::BasicLandType(_)
                    | EvaluationValue::CreatureType(_)
                    | EvaluationValue::Player(_)
                    | EvaluationValue::Ability(_)
                    | EvaluationValue::Object(_)
                    | EvaluationValue::Region(_)
                    | EvaluationValue::TokenDefinition(_)
                    | EvaluationValue::Duration(_)
                    | EvaluationValue::ScheduleBoundary(_)
                    | EvaluationValue::VoteDomain(_)
                    | EvaluationValue::EntryValueDomain(_)
                    | EvaluationValue::CapturedRule(_)
                    | EvaluationValue::CombatMembership(_)
                    | EvaluationValue::Target(_)
                    | EvaluationValue::TargetSet(_)
                    | EvaluationValue::ObjectSet(_)
                    | EvaluationValue::PlayerSet(_)
                    | EvaluationValue::Subtype(_)
                    | EvaluationValue::CreatureTypes(_)
                    | EvaluationValue::PlayerColors(_)
                    | EvaluationValue::DamageResult(_)
                    | EvaluationValue::ResolvedDamage(_),
                )
                | None => return None,
            };
            if domain.decision_kind() != *kind || prior.len() == 32 {
                return None;
            }
            // A list with no possible instruction or no matching player asked nothing.
            if matches!(
                domain,
                vizier_rules::ScalarChoiceKind::BranchSubset(0)
                    | vizier_rules::ScalarChoiceKind::PlayerSubset(0)
            ) {
                continue;
            }
            let answer = match values.get(usize::from(out.index))? {
                Some(EvaluationValue::CardName(value)) => DecisionValue::CardName(*value),
                Some(EvaluationValue::Color(value)) => DecisionValue::Color(*value),
                Some(EvaluationValue::Bool(value)) => DecisionValue::Bool(*value),
                Some(EvaluationValue::BasicLandType(value)) => DecisionValue::BasicLandType(*value),
                Some(EvaluationValue::CreatureType(value)) => DecisionValue::CreatureType(*value),
                Some(EvaluationValue::CounterKind(value)) => DecisionValue::CounterKind(*value),
                Some(EvaluationValue::Player(value)) => DecisionValue::Player(*value),
                Some(EvaluationValue::Int(value))
                    if domain == vizier_rules::ScalarChoiceKind::LandType =>
                {
                    DecisionValue::LandType(vizier_content_magic::LandType::from_tag(
                        (*value).try_into().ok()?,
                    )?)
                }
                Some(EvaluationValue::Int(value))
                    if matches!(domain, vizier_rules::ScalarChoiceKind::CardTypeSubset(_)) =>
                {
                    DecisionValue::CardType(vizier_content_magic::DeckCardType::from_runtime_tag(
                        *value,
                    )?)
                }
                Some(EvaluationValue::Int(value))
                    if matches!(
                        domain,
                        vizier_rules::ScalarChoiceKind::Branch(_)
                            | vizier_rules::ScalarChoiceKind::BranchSubset(_)
                            | vizier_rules::ScalarChoiceKind::NumberRange { .. }
                            | vizier_rules::ScalarChoiceKind::NumberPair { .. }
                            | vizier_rules::ScalarChoiceKind::EnergyAmount
                            | vizier_rules::ScalarChoiceKind::LifeAmount
                    ) =>
                {
                    DecisionValue::VoteOption((*value).try_into().ok()?)
                }
                Some(
                    EvaluationValue::DecisionOptions(_)
                    | EvaluationValue::CounterKindOptions(_)
                    | EvaluationValue::PendingChoice(_)
                    | EvaluationValue::Int(_)
                    | EvaluationValue::Ability(_)
                    | EvaluationValue::Object(_)
                    | EvaluationValue::Region(_)
                    | EvaluationValue::TokenDefinition(_)
                    | EvaluationValue::Duration(_)
                    | EvaluationValue::ScheduleBoundary(_)
                    | EvaluationValue::VoteDomain(_)
                    | EvaluationValue::EntryValueDomain(_)
                    | EvaluationValue::CapturedRule(_)
                    | EvaluationValue::CombatMembership(_)
                    | EvaluationValue::Target(_)
                    | EvaluationValue::TargetSet(_)
                    | EvaluationValue::ObjectSet(_)
                    | EvaluationValue::PlayerSet(_)
                    | EvaluationValue::Subtype(_)
                    | EvaluationValue::CreatureTypes(_)
                    | EvaluationValue::PlayerColors(_)
                    | EvaluationValue::DamageResult(_)
                    | EvaluationValue::ResolvedDamage(_),
                )
                | None => return None,
            };
            if !answer.is_in(domain) {
                return None;
            }
            prior.push(answer);
        } else if crate::game::resolution_evaluation::read_only_operation(operation)
            || matches!(operation, Operation::If { then_operations, else_operations, .. } if then_operations.is_empty() && matches!(else_operations.as_slice(), [Operation::Return]))
        {
        } else if crate::game::resolution_evaluation::committed_prefix_operation(operation) {
            committed = true;
        } else {
            return None;
        }
    }
    Some((prior, committed))
}

fn scalar_operations<'a>(
    program: &'a vizier_rules::Program,
    evaluation: &ProgramEvaluation,
) -> Option<Vec<&'a Operation>> {
    use crate::state::EvaluationBranch;
    let cursor = &evaluation.continuation.cursor;
    let mut operations = program.operations.as_slice();
    let mut prefix = Vec::new();
    if let Some(frame) = cursor.frames.last() {
        if cursor
            .frames
            .iter()
            .any(|frame| frame.iteration.is_some() || frame.group.is_some())
        {
            return None;
        }
        for step in &frame.path {
            prefix.extend(operations.get(..step.instruction as usize)?);
            let Operation::If {
                condition,
                then_operations,
                else_operations,
            } = operations.get(step.instruction as usize)?
            else {
                return None;
            };
            let Some(Some(EvaluationValue::Bool(value))) = evaluation
                .continuation
                .registers
                .values
                .get(usize::from(condition.index))
            else {
                return None;
            };
            operations = match step.branch {
                EvaluationBranch::Then if *value => then_operations,
                EvaluationBranch::Else if !*value => else_operations,
                EvaluationBranch::Then
                | EvaluationBranch::Else
                | EvaluationBranch::Iteration
                | EvaluationBranch::Simultaneous
                | EvaluationBranch::ZoneMoveThen => return None,
            };
        }
        prefix.extend(operations.get(..frame.next as usize)?);
    } else {
        prefix.extend(operations.get(..cursor.root_next as usize)?);
    }
    Some(prefix)
}
