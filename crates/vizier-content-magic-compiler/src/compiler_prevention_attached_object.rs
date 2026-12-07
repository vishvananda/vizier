//! A chosen source's next damage event is prevented from the attached object.

use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(super) fn lower(effect: &crate::EffectSpec) -> Option<Program> {
    if !matches!(
        effect,
        crate::EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
            amount: crate::DamagePreventionAmount::All,
            subject: crate::DamagePreventionSubject::Recipient(
                crate::EffectRecipient::AttachedObject
            ),
            source: crate::DamageSourceSpec::Chosen { color: None },
            kind: crate::PreventedDamageKind::Any,
            rider: crate::DamagePreventionRider::None,
        })
    ) {
        return None;
    }
    let protected = Register::new(0, ValueType::Target);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![protected],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ShieldObjectFromChosenSource),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::ShieldObjectFromChosenSource,
                inputs: vec![protected],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}
