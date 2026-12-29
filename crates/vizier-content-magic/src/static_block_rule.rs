//! The static block rules over the shared object predicate (rule 509.1b).
//! Each program is one `EmitProhibition` without a captured object. With
//! `BlockAffected` the selector of the contribution names the attackers, and
//! the engine tests the predicate on each blocker. With `BlockByAffected` it
//! names the blockers, and the engine tests the predicate on each attacker.
//! With `RequireBlockBy` it names the attackers, and the predicate the
//! creatures that must block them (rule 509.1c). With `DragsAttackers` it
//! names attackers, and the predicate the creatures that attack if one of
//! them does (rule 508.1d). With `AttackNeedsCompanion` and
//! `BlockNeedsCompanion` it names the restricted permanent, and the predicate
//! the creature that must also attack or block (rules 508.1c and 509.1b).
//! The predicate reads its inputs as the rule is applied: a subtype word,
//! the controller of the source of the rule, or a number of the source or of
//! its host.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{
    Capability, ObjectPredicate, Operation, PlayerCombatRule, Program, ProgramKind, ProhibitedAct,
    QueryKind, Register, TargetedBy, ValueType,
};

use crate::StaticOperation;

/// One input of the predicate of a block rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleOperand {
    /// A subtype word.
    Word(String),
    /// The controller of the source of the rule.
    You,
    /// The player chosen for the source of the rule (rule 607.2d).
    ChosenPlayer,
    /// The source of the rule itself (rule 201.5).
    Source,
    SourcePower,
    SourceToughness,
    /// The power of the permanent that the source is attached to.
    HostPower,
    HostToughness,
    /// A count that the card states.
    Number(i64),
    /// A read-only program over the rule's source and its controller that
    /// yields the integer bound in `register` (rules 509.1b and 613.11).
    Counted {
        program: Box<Program>,
        register: u16,
    },
}

/// What a register of the program holds.
enum Held {
    Operand(RuleOperand),
    Source,
    Host,
}

/// `None` is every other program, which keeps its own owner.
pub(crate) fn decode(program: &Program) -> Option<StaticOperation> {
    if program.kind != ProgramKind::ContinuousContribution || !program.captures.is_empty() {
        return None;
    }
    let [
        reads @ ..,
        Operation::EmitProhibition {
            act,
            predicate,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let simple_caps = program
        .required_capabilities
        .iter()
        .all(|capability| *capability == Capability::StateQuery);
    if matches!(act, ProhibitedAct::ByPlayer(_)) {
        if !simple_caps {
            return None;
        }
        let ProhibitedAct::ByPlayer(rule) = *act else {
            return None;
        };
        return by_player(program, reads, rule, predicate.as_ref(), inputs);
    }
    if matches!(act, ProhibitedAct::BeTargeted(_)) {
        if !simple_caps {
            return None;
        }
        let ProhibitedAct::BeTargeted(by) = *act else {
            return None;
        };
        return targeted(program, reads, by, predicate.as_ref(), inputs);
    }
    if *act == ProhibitedAct::AttachOnlyTo {
        let predicate = predicate.as_ref()?;
        let operands = operands(program, reads, inputs)?;
        if !crate::blocker_predicate_is_supported(predicate)
            || !operands
                .iter()
                .all(|operand| matches!(operand, RuleOperand::Word(_)))
        {
            return None;
        }
        return Some(StaticOperation::AttachOnlyTo {
            hosts: predicate.clone(),
            operands,
        });
    }
    if !matches!(
        act,
        ProhibitedAct::BlockAffected
            | ProhibitedAct::BlockByAffected
            | ProhibitedAct::RequireBlockBy { .. }
            | ProhibitedAct::DragsAttackers
            | ProhibitedAct::AttackNeedsCompanion
            | ProhibitedAct::BlockNeedsCompanion
    ) {
        return None;
    }
    let predicate = predicate.as_ref()?;
    let operands = if simple_caps {
        operands(program, reads, inputs).or_else(|| counted_operands(program, reads, inputs))?
    } else {
        counted_operands(program, reads, inputs)?
    };
    if !crate::related_predicate_is_supported(predicate, &operands) {
        return None;
    }
    Some(if let ProhibitedAct::RequireBlockBy { each } = *act {
        StaticOperation::RequiredBlockers {
            each,
            blockers: predicate.clone(),
            operands,
        }
    } else if matches!(
        act,
        ProhibitedAct::AttackNeedsCompanion | ProhibitedAct::BlockNeedsCompanion
    ) {
        StaticOperation::RequiredCompanion {
            act: *act,
            companions: predicate.clone(),
            operands,
        }
    } else if *act == ProhibitedAct::DragsAttackers {
        StaticOperation::DraggedAttackers {
            followers: predicate.clone(),
            operands,
        }
    } else if *act == ProhibitedAct::BlockByAffected {
        StaticOperation::CantBlockDescribed {
            attackers: predicate.clone(),
            operands,
        }
    } else {
        StaticOperation::CantBeBlockedByDescribed {
            blockers: predicate.clone(),
            operands,
        }
    })
}

/// A rule about what a player controls or is. Its permanents are described
/// by subtype words and the facts of each permanent alone.
fn by_player(
    program: &Program,
    reads: &[Operation],
    rule: PlayerCombatRule,
    predicate: Option<&ObjectPredicate>,
    inputs: &[Register],
) -> Option<StaticOperation> {
    let operands = operands(program, reads, inputs)?;
    let stated = if rule.reads_number() {
        matches!(operands.as_slice(), [RuleOperand::Number(_)])
    } else {
        operands
            .iter()
            .all(|operand| matches!(operand, RuleOperand::Word(_)))
    };
    if !stated || predicate.is_some() != rule.reads_permanents() {
        return None;
    }
    if predicate
        .is_some_and(|predicate| !crate::related_predicate_is_supported(predicate, &operands))
    {
        return None;
    }
    Some(StaticOperation::ByPlayer {
        rule,
        predicate: predicate.cloned(),
        operands,
    })
}

/// A rule about the spells and abilities that can target the object (rules
/// 115.4 and 702.11b). Their sources are described by subtype words and the
/// facts of each object alone.
fn targeted(
    program: &Program,
    reads: &[Operation],
    by: TargetedBy,
    predicate: Option<&ObjectPredicate>,
    inputs: &[Register],
) -> Option<StaticOperation> {
    let operands = operands(program, reads, inputs)?;
    if operands
        .iter()
        .any(|operand| !matches!(operand, RuleOperand::Word(_) | RuleOperand::You))
        || predicate
            .is_some_and(|predicate| !crate::related_predicate_is_supported(predicate, &operands))
    {
        return None;
    }
    Some(StaticOperation::CantBeTargetedBy {
        by,
        predicate: predicate.cloned(),
        operands,
    })
}

/// The operand in each input register. Any other operation refuses the
/// program.
pub(crate) fn operands(
    program: &Program,
    reads: &[Operation],
    inputs: &[Register],
) -> Option<Vec<RuleOperand>> {
    let mut held = Vec::with_capacity(program.parameters.len() + reads.len());
    for parameter in &program.parameters {
        let value = if parameter.value_type == ValueType::Object {
            Held::Source
        } else if parameter.value_type == ValueType::Player {
            Held::Operand(RuleOperand::You)
        } else {
            return None;
        };
        held.push((*parameter, value));
    }
    for operation in reads {
        if let Operation::ConstSubtype { out, value } = operation
            && out.value_type == ValueType::Subtype
            && !value.is_empty()
        {
            held.push((*out, Held::Operand(RuleOperand::Word(value.clone()))));
        } else if let Operation::ConstInt { out, value } = operation
            && out.value_type == ValueType::Int
        {
            held.push((*out, Held::Operand(RuleOperand::Number(*value))));
        } else if let Operation::Query { out, kind, inputs } = operation
            && let [object] = inputs.as_slice()
        {
            let value = read(*kind, find(&held, *object)?)?;
            held.push((*out, value));
        } else {
            return None;
        }
    }
    inputs
        .iter()
        .map(|input| match find(&held, *input)? {
            Held::Operand(operand) => Some(operand.clone()),
            Held::Source => Some(RuleOperand::Source),
            Held::Host => None,
        })
        .collect()
}

pub(crate) fn counted_operands(
    program: &Program,
    reads: &[Operation],
    inputs: &[Register],
) -> Option<Vec<RuleOperand>> {
    let mut operations = reads.to_vec();
    operations.push(Operation::Return);
    let counted = Program {
        version: program.version,
        continuation_version: program.continuation_version,
        kind: ProgramKind::TriggerCondition,
        parameters: program.parameters.clone(),
        captures: Vec::new(),
        required_capabilities: program.required_capabilities.clone(),
        operations,
    };
    if !crate::guards_declared_rule(&counted) {
        return None;
    }
    let mut words = Vec::new();
    let mut numbers = Vec::new();
    for operation in reads {
        if let Operation::ConstSubtype { out, value } = operation
            && out.value_type == ValueType::Subtype
            && !value.is_empty()
        {
            words.push((*out, value.clone()));
        } else if let Operation::ConstInt { out, value } = operation
            && out.value_type == ValueType::Int
        {
            numbers.push((*out, *value));
        }
    }
    inputs
        .iter()
        .map(|input| {
            if program.parameters.contains(input) {
                if input.value_type == ValueType::Object {
                    Some(RuleOperand::Source)
                } else if input.value_type == ValueType::Player {
                    Some(RuleOperand::You)
                } else {
                    None
                }
            } else if let Some((_, word)) = words.iter().find(|(out, _)| out == input) {
                Some(RuleOperand::Word(word.clone()))
            } else if let Some((_, value)) = numbers.iter().find(|(out, _)| out == input) {
                Some(RuleOperand::Number(*value))
            } else if input.value_type == ValueType::Int {
                Some(RuleOperand::Counted {
                    program: Box::new(counted.clone()),
                    register: input.index,
                })
            } else {
                None
            }
        })
        .collect()
}

fn find(held: &[(Register, Held)], register: Register) -> Option<&Held> {
    held.iter()
        .find(|(candidate, _)| *candidate == register)
        .map(|(_, value)| value)
}

fn read(kind: QueryKind, object: &Held) -> Option<Held> {
    let host = match object {
        Held::Source => false,
        Held::Host => true,
        Held::Operand(_) => return None,
    };
    if kind == QueryKind::AttachedObject {
        return (!host).then_some(Held::Host);
    }
    let operand = if kind == QueryKind::ObjectPower {
        if host {
            RuleOperand::HostPower
        } else {
            RuleOperand::SourcePower
        }
    } else if kind == QueryKind::ObjectToughness {
        if host {
            RuleOperand::HostToughness
        } else {
            RuleOperand::SourceToughness
        }
    } else {
        return None;
    };
    Some(Held::Operand(operand))
}
