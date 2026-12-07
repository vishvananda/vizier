//! One typed cast-trigger and lowering contract for captured source-spell copy counts.
use crate::{AbilityAst, AbilityZone, EffectSpec, SpellCopySpec};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(super) fn cast_trigger(copy: SpellCopySpec) -> AbilityAst {
    let trigger = Box::new(crate::TriggerSpec {
        event: crate::TriggerEventKind::SpellCast,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: crate::SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: crate::TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: crate::TriggerSubject::Any,
        resolution_payment: None,
        resolution_sacrifice: None,
    });
    AbilityAst::TriggeredEffects {
        trigger,
        active_zones: vec![AbilityZone::Stack],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::CopyTargetSpell(copy)],
        duration: None,
    }
}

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
