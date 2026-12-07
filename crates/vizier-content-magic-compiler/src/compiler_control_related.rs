use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority, Operation,
    Program, ProgramKind, Register, ValueType,
};

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        crate::EffectSpec::AcquireControlOfRelatedObjects {
            controller: crate::EffectPlayer::AbilityController,
            selector,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let duration = crate::compiler_continuous_effect::duration_kind(spec.duration.clone()?);
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let controller = Register::new(2, ValueType::Player);
    let mut next = 3;
    let mut operations = Vec::new();
    let objects = crate::compiler_object_set::select_related_objects(
        selector,
        source,
        &mut next,
        &mut operations,
    )?;
    let object = Register::new(next, ValueType::Object);
    next += 1;
    let target = Register::new(next, ValueType::Target);
    next += 1;
    let controller_target = Register::new(next, ValueType::Target);
    next += 1;
    let duration_register = Register::new(next, ValueType::Duration);
    operations.push(Operation::ForEach {
        collection: objects,
        item: object,
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: object,
            },
            Operation::AsTarget {
                out: controller_target,
                input: controller,
            },
            Operation::Capture {
                capture_tag: crate::compiler_continuous_effect::TARGET_CAPTURE,
                value: target,
            },
            Operation::Capture {
                capture_tag: crate::compiler_continuous_effect::CONTROLLER_CAPTURE,
                value: controller_target,
            },
            Operation::ConstDuration {
                out: duration_register,
                value: duration,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration_register],
                continuation_slot: None,
                item_bound: 1,
            },
        ],
    });
    operations.push(Operation::Return);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: match spec.kind {
            crate::AbilityKind::Triggered => ProgramKind::TriggerResolution,
            crate::AbilityKind::Activated | crate::AbilityKind::Spell => ProgramKind::Resolution,
            crate::AbilityKind::Static => return None,
        },
        parameters: vec![source, ability, controller],
        captures: crate::compiler_continuous_captures::target_controller_effect_captures(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations,
    })
}
