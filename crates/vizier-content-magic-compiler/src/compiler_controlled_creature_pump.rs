//! Resolution-time controlled-creature count for an ordinary targeted pump.
use std::collections::BTreeSet;

use crate::{AbilitySpec, EffectDuration, EffectRecipient, EffectSpec, NumberExpr, NumberQuery};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    QueryKind, Register, ValueType,
};

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Pump {
            power,
            toughness,
            recipient: EffectRecipient::Target,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let count = NumberExpr::Extension(NumberQuery::ControlledCreatureCount);
    (*power == count
        && *toughness == count
        && spec.duration == Some(EffectDuration::UntilEndOfTurn))
    .then_some(())?;

    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let controller = Register::new(2, ValueType::Player);
    let filter = Register::new(3, ValueType::Int);
    let amount = Register::new(4, ValueType::Int);
    let duration = Register::new(5, ValueType::Duration);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, ability, controller],
        captures: crate::compiler_continuous_captures::effect_captures(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: filter,
                value: -1,
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ControlledPermanentCount,
                inputs: vec![controller, filter],
            },
            Operation::Capture {
                capture_tag: 0,
                value: target,
            },
            Operation::Capture {
                capture_tag: 1,
                value: amount,
            },
            Operation::Capture {
                capture_tag: 2,
                value: amount,
            },
            Operation::ConstDuration {
                out: duration,
                value: vizier_rules::DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}
