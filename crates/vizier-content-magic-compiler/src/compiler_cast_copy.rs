//! One typed cast-trigger and lowering contract for captured source-spell copy counts.
use crate::{EffectSpec, SpellCopySpec};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(super) fn lower_optional(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::Optional {
            chooser: None,
            effects,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (spec.trigger.as_ref()?.event == crate::TriggerEventKind::SpellCast
        && matches!(effects.as_slice(), [effect] if **effect == EffectSpec::CopyTargetSpell(SpellCopySpec::SourceOnce)))
    .then(vizier_content_magic::casualty::copy_program)
}

pub(super) fn lower() -> Program {
    let source = Register::new(0, ValueType::Object);
    let count = Register::new(1, ValueType::Int);
    let kind = ActionKind::CopyStackObject;
    let mut required_capabilities =
        std::collections::BTreeSet::from([Capability::CoreAction(kind)]);
    required_capabilities.extend(kind.contract().required_capabilities.iter().copied());
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, count],
        captures: Vec::new(),
        required_capabilities,
        operations: vec![
            Operation::ApplyAction {
                kind,
                inputs: vec![source, count],
                continuation_slot: Some(0),
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}
