//! Scale ordinary numeric payoff programs by their completed ballot counts.
use crate::compiler_object_set::RegisterAllocator;
use crate::compiler_voting::VotingOutcome;
use crate::{AbilitySpec, EffectPrimitive, EffectSpec};
use std::collections::BTreeSet;
#[path = "compiler_voting_spell_lower.rs"]
mod spells;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, MAXIMUM_BOUNDED_ITEMS, Operation, Program,
    ProgramKind, Register, VOTE_FIRST_COUNT_CAPTURE, VOTE_SECOND_COUNT_CAPTURE, ValueType,
};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if let Some(program) = spells::lower(spec) {
        return Some(program);
    }
    let [EffectSpec::Primitive(EffectPrimitive::ConductVote(vote))] = spec.effects.as_slice()
    else {
        return None;
    };
    let VotingOutcome::PerVote { first, second } = &vote.outcome else {
        return None;
    };
    let source = Register::new(0, ValueType::Object);
    let player = Register::new(1, ValueType::Player);
    let ability = Register::new(2, ValueType::Ability);
    let target = Register::new(3, ValueType::Target);
    let objects = Register::new(4, ValueType::ObjectSet);
    let domain = Register::new(5, ValueType::VoteDomain);
    let mut program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if spec.kind == crate::AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![source, player, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ConductVote),
        ]),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: source,
            },
            Operation::AsObjectSet {
                out: objects,
                input: source,
            },
            Operation::ConstVoteDomain {
                out: domain,
                value: vote.domain.clone(),
            },
            Operation::ApplyAction {
                kind: ActionKind::ConductVote,
                inputs: vec![player, objects, domain],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
        ],
    };
    let mut registers = RegisterAllocator::at(6);
    for (effects, tag) in [
        (first, VOTE_FIRST_COUNT_CAPTURE),
        (second, VOTE_SECOND_COUNT_CAPTURE),
    ] {
        let count = registers.next(ValueType::Int);
        program.captures.push(CaptureSpec {
            tag,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        });
        program.operations.push(Operation::LoadCapture {
            out: count,
            capture_tag: tag,
        });
        for effect in effects {
            let body = payoff(spec, effect, &mut program, &mut registers)?;
            program
                .operations
                .extend(scale(body, count, &mut registers)?);
        }
    }
    program.operations.push(Operation::Return);
    Some(program)
}

fn payoff(
    spec: &AbilitySpec,
    effect: &EffectSpec,
    program: &mut Program,
    registers: &mut RegisterAllocator,
) -> Option<Vec<Operation>> {
    let mut ordinary = spec.clone();
    ordinary.effects = vec![effect.clone()];
    let mut payoff = crate::compiler::lower_spec(&ordinary);
    if !payoff.captures.is_empty() || payoff.operations.pop()? != Operation::Return {
        return None;
    }
    let offset = registers.index();
    let count = crate::compiler::spell_cantrip::next_register_index(&payoff)?;
    let map = |r: Register| {
        if payoff.parameters.contains(&r) {
            match r.value_type {
                ValueType::Object => Register::new(0, ValueType::Object),
                ValueType::Player => Register::new(1, ValueType::Player),
                ValueType::Ability => Register::new(2, ValueType::Ability),
                ValueType::Target => Register::new(3, ValueType::Target),
                _ => Register::new(offset + r.index, r.value_type),
            }
        } else {
            Register::new(offset + r.index, r.value_type)
        }
    };
    for parameter in &payoff.parameters {
        let mapped = map(*parameter);
        if mapped.index >= offset {
            program.parameters.push(mapped);
        }
    }
    let mut operations = payoff.operations.clone();
    crate::compiler_program_remap::operations(&mut operations, &map, 1);
    *registers = RegisterAllocator::at(offset.checked_add(count)?);
    program
        .required_capabilities
        .extend(payoff.required_capabilities);
    Some(operations)
}

// Numeric payoffs form one event scaled by the tally, preserving simultaneous
// token creation and a single counter/life-change event for all matching votes.
fn scale(
    mut operations: Vec<Operation>,
    votes: Register,
    registers: &mut RegisterAllocator,
) -> Option<Vec<Operation>> {
    let amount = match operations.last()? {
        Operation::ProposeEvent {
            kind:
                vizier_rules::ProposalKind::CounterChange | vizier_rules::ProposalKind::CreateToken,
            inputs,
        } => *inputs.get(2)?,
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::LifeChange,
            inputs,
        } => *inputs.get(1)?,
        _ => return None,
    };
    let scaled = registers.next(ValueType::Int);
    let Operation::ProposeEvent { inputs, .. } = operations.last_mut()? else {
        return None;
    };
    for operand in inputs {
        if *operand == amount {
            *operand = scaled;
        }
    }
    operations.insert(
        operations.len() - 1,
        Operation::CheckedMultiply {
            out: scaled,
            left: amount,
            right: votes,
        },
    );
    Some(operations)
}
