//! Lower a life exchange with a validated target group.

use crate::{AbilityKind, AbilitySpec, EffectPrimitive, EffectSpec, TargetSpecPredicate};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(super) fn lower(spec: &AbilitySpec, effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::Primitive(EffectPrimitive::ExchangeLifeTotals {
        two_targets,
        maximum_difference,
    }) = effect
    else {
        return None;
    };
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    let count = if *two_targets { 2 } else { 1 };
    if !matches!(spec.kind, AbilityKind::Spell | AbilityKind::Activated)
        || !matches!(
            target.predicate,
            TargetSpecPredicate::Player | TargetSpecPredicate::OpponentPlayer
        )
        || target.minimum != count
        || target.maximum != count
        || (*two_targets
            && (!target.distinct
                || target.predicate != TargetSpecPredicate::Player
                || maximum_difference.is_some()))
        || spec.duration.is_some()
    {
        return None;
    }
    let value = match maximum_difference {
        Some(maximum) => i64::try_from(*maximum).ok()?,
        None => -1,
    };
    let first = Register::new(0, ValueType::Player);
    let second = Register::new(1, ValueType::Player);
    let limit = Register::new(2, ValueType::Int);
    let kind = ActionKind::ExchangeLifeTotals;
    let mut operations = vec![Operation::ValidateTarget {
        target: first,
        target_spec: 1,
    }];
    let mut participants = [second, first];
    if *two_targets {
        operations.push(Operation::ValidateTarget {
            target: second,
            target_spec: 1,
        });
        participants = [first, second];
    }
    operations.extend([
        Operation::ConstInt { out: limit, value },
        Operation::ApplyAction {
            kind,
            inputs: vec![participants[0], participants[1], limit],
            item_bound: 2,
            continuation_slot: None,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![first, second],
        captures: Vec::new(),
        required_capabilities: [
            Capability::TargetValidation,
            Capability::CoreAction(kind),
            Capability::LifeChangeProposal,
        ]
        .into(),
        operations,
    })
}
