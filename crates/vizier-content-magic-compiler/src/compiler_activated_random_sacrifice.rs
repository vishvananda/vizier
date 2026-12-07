use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

use crate::EffectSpec;

pub(super) fn is_random_target_sacrifice(effect: &EffectSpec) -> bool {
    matches!(
        effect,
        EffectSpec::BinaryBranch {
            kind: crate::BinaryBranchKind::Random,
            success,
            failure,
        } if success.is_empty()
            && matches!(failure.as_slice(), [EffectSpec::SacrificeBoundObject])
    )
}

pub(super) fn lower_delayed_random_target_sacrifice() -> Program {
    let subject = Register::new(0, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CoinFlipTargetSacrifice,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::CoinFlipTargetSacrifice,
                inputs: vec![subject],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn random_target_sacrifice_effect() -> EffectSpec {
    EffectSpec::BinaryBranch {
        kind: crate::BinaryBranchKind::Random,
        success: Vec::new(),
        failure: vec![EffectSpec::SacrificeBoundObject],
    }
}
