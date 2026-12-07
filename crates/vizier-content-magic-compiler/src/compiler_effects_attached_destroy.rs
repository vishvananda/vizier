use std::collections::BTreeSet;

use crate::{EffectRecipient, EffectSpec};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(super) fn lower(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::DestroyObject {
        recipient: EffectRecipient::AttachedObject,
        regeneration_allowed,
    } = effect
    else {
        return None;
    };
    let contract = ActionKind::DestroyObject.contract();
    debug_assert_eq!(contract.inputs, &[ValueType::Target, ValueType::Bool]);
    // Untargeted attached recipients use the resolution binder's Target slot.
    // An Object parameter would bind the Aura itself.
    let target = Register::new(0, ValueType::Target);
    let regeneration = Register::new(1, ValueType::Bool);
    let mut required_capabilities =
        BTreeSet::from([Capability::CoreAction(ActionKind::DestroyObject)]);
    required_capabilities.extend(contract.required_capabilities.iter().copied());
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities,
        operations: vec![
            Operation::ConstBool {
                out: regeneration,
                value: *regeneration_allowed,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObject,
                inputs: vec![target, regeneration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}
