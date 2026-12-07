//! CR 701.36: non-target copying of a controlled creature token, once per repetition.
use crate::{AbilityKind, AbilitySpec, EffectSpec, NumberExpr, NumberVariable};
use std::collections::BTreeSet;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(super) fn lower_effect(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::Populate { times } = effect else {
        return None;
    };
    program(times, kind)
}

pub(super) fn lower_composed(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(movement)),
        populate @ EffectSpec::Populate { .. },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let mut primary = crate::compiler_effects::lower_direct_effect(
        &EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(movement.clone())),
        spec.kind,
        false,
    )?;
    let EffectSpec::Populate {
        times: NumberExpr::Constant(times),
    } = populate
    else {
        return None;
    };
    let count = Register::new(11, ValueType::Int);
    primary.operations.pop();
    primary.operations.extend([
        Operation::ConstInt {
            out: count,
            value: *times,
        },
        Operation::ApplyAction {
            kind: ActionKind::Populate,
            inputs: vec![primary.parameters[1], count],
            continuation_slot: Some(0),
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    primary.required_capabilities.extend([
        Capability::CoreAction(ActionKind::Populate),
        Capability::CreateTokenProposal,
        Capability::PlayerDecision,
    ]);
    Some(primary)
}

fn program(times: &NumberExpr, kind: AbilityKind) -> Option<Program> {
    let kind = match kind {
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
        AbilityKind::Static => return None,
    };
    let player = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    let mut parameters = vec![player];
    let mut operations = Vec::new();
    match times {
        NumberExpr::Constant(value) if *value >= 0 => operations.push(Operation::ConstInt {
            out: count,
            value: *value,
        }),
        NumberExpr::Variable(NumberVariable::ChosenX) => parameters.push(count),
        _ => return None,
    }
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::Populate,
            inputs: vec![player, count],
            continuation_slot: Some(0),
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::PlayerDecision,
            Capability::CreateTokenProposal,
            Capability::CoreAction(ActionKind::Populate),
        ]),
        operations,
    })
}

#[cfg(test)]
#[path = "compiler_populate_tests.rs"]
pub(crate) mod tests;
