//! Decoding of `ProhibitedAct::ReplaceCount`: a replacement of counters about
//! to be put or tokens about to be created (rules 614.1a and 616.1).

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{CountRule, ObjectPredicate, Operation, Program, ProhibitedAct};

use crate::{RuleOperand, StaticRestriction, StaticRestrictionError};

/// A count rule with the predicate and the inputs that the predicate reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticCountRule {
    pub rule: CountRule,
    /// The permanent that gets counters, or the token that would be created.
    /// Without one, every one.
    pub predicate: Option<ObjectPredicate>,
    pub operands: Vec<RuleOperand>,
}

/// The count rule that a program states. `None` is a program without this act.
/// An error is a malformed program with it.
pub(crate) fn decode(
    program: &Program,
) -> Option<Result<StaticRestriction, StaticRestrictionError>> {
    let [
        reads @ ..,
        Operation::EmitProhibition {
            act: ProhibitedAct::ReplaceCount,
            predicate,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    Some(rule(program, reads, predicate.as_ref(), inputs).ok_or(StaticRestrictionError))
}

fn rule(
    program: &Program,
    reads: &[Operation],
    predicate: Option<&ObjectPredicate>,
    inputs: &[vizier_rules::Register],
) -> Option<StaticRestriction> {
    if !program.captures.is_empty() {
        return None;
    }
    let mut operands = crate::static_block_rule::operands(program, reads, inputs)?;
    let stated = operands
        .len()
        .checked_sub(CountRule::OPERANDS)
        .map(|at| operands.split_off(at))?
        .into_iter()
        .map(|operand| match operand {
            RuleOperand::Number(number) => Some(number),
            RuleOperand::Word(_)
            | RuleOperand::You
            | RuleOperand::Source
            | RuleOperand::ChosenPlayer
            | RuleOperand::SourcePower
            | RuleOperand::SourceToughness
            | RuleOperand::HostPower
            | RuleOperand::HostToughness
            | RuleOperand::Counted { .. } => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let rule = CountRule::from_operands(&stated)?;
    // A filtered event would require different history from the first
    // creation of any tokens. No predicate or input is valid on this tag.
    if rule.event == vizier_rules::CountEvent::FirstTokens
        && (predicate.is_some() || !operands.is_empty())
    {
        return None;
    }
    let readable = operands.iter().all(|operand| match operand {
        RuleOperand::Word(_) | RuleOperand::You | RuleOperand::Source => true,
        RuleOperand::Number(_)
        | RuleOperand::ChosenPlayer
        | RuleOperand::SourcePower
        | RuleOperand::SourceToughness
        | RuleOperand::HostPower
        | RuleOperand::HostToughness
        | RuleOperand::Counted { .. } => false,
    });
    if !readable
        || predicate
            .is_some_and(|predicate| !crate::related_predicate_is_supported(predicate, &operands))
    {
        return None;
    }
    Some(StaticRestriction::CountRule(Box::new(StaticCountRule {
        rule,
        predicate: predicate.cloned(),
        operands,
    })))
}
