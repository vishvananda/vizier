//! Fixed counter phrases on one shared target, independent of ability words.
use crate::{AbilitySpec, CounterChangeAmount, EffectRecipient, EffectSpec};
use std::collections::BTreeSet;
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, Register, ValueType,
};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != crate::AbilityKind::Activated
        || spec.targets.len() != 1
        || spec.effects.is_empty()
        || spec.mode_choice.is_some()
        || spec.duration.is_some()
    {
        return None;
    }
    if matches!(
        spec.effects.as_slice(),
        [EffectSpec::Primitive(
            crate::EffectPrimitive::ChangeObjectCounters {
                amount: CounterChangeAmount::Fixed(1),
                ..
            }
        )]
    ) {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    let mut operations = vec![Operation::ValidateTarget {
        target,
        target_spec: 1,
    }];
    for (index, effect) in spec.effects.iter().enumerate() {
        let EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(counter),
            amount: CounterChangeAmount::Fixed(count),
            recipient: EffectRecipient::Target,
        }) = effect
        else {
            return None;
        };
        (*count > 0).then_some(())?;
        let slot = u16::try_from(index.checked_mul(2)?.checked_add(1)?).ok()?;
        let kind = Register::new(slot, ValueType::Int);
        let amount = Register::new(slot.checked_add(1)?, ValueType::Int);
        operations.extend([
            Operation::ConstInt {
                out: kind,
                value: counter.runtime_tag(),
            },
            Operation::ConstInt {
                out: amount,
                value: *count,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![target, kind, amount],
            },
        ]);
    }
    operations.push(Operation::Return);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CounterChangeProposal,
        ]),
        operations,
    })
}
