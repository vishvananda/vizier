//! A nonmana activation trigger copies its observed stack ability, not its source permanent.
use crate::{AbilityAst, AbilityZone, SpellCopySpec};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(crate) fn copy_nonmana_activated_ability() -> (AbilityAst, &'static str, &'static str) {
    let mut ast = crate::compiler_cast_copy::cast_trigger(SpellCopySpec::SourceActivatedAbility);
    let AbilityAst::TriggeredEffects {
        trigger,
        active_zones,
        ..
    } = &mut ast
    else {
        unreachable!("copy trigger has a triggered definition");
    };
    trigger.event = crate::TriggerEventKind::AbilityActivated;
    trigger.activation_kind_filter = crate::TriggerActivationKindFilter::NonMana;
    *active_zones = vec![AbilityZone::Battlefield];
    (
        ast,
        "trigger.copy_nonmana_activated_ability",
        "trigger.copy_nonmana_activated_ability",
    )
}

pub(super) fn program() -> Program {
    let player = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let count = Register::new(2, ValueType::Int);
    let kind = ActionKind::CopyStackObject;
    let mut required_capabilities =
        std::collections::BTreeSet::from([Capability::CoreAction(kind)]);
    required_capabilities.extend(kind.contract().required_capabilities.iter().copied());
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, source],
        captures: Vec::new(),
        required_capabilities,
        operations: vec![
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ApplyAction {
                kind,
                inputs: vec![source, count],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
