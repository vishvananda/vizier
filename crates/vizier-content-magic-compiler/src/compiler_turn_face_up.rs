use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

fn instruction(effect: &crate::EffectSpec) -> Option<(crate::FaceUpSubject, bool)> {
    match effect {
        crate::EffectSpec::TurnSourceFaceUp { subject } => Some((*subject, false)),
        crate::EffectSpec::TurnSourceFaceUpWithPlusOneCounter => {
            Some((crate::FaceUpSubject::Source, true))
        }
        _ => None,
    }
}

pub(super) fn lower_effect(effect: &crate::EffectSpec) -> Option<Program> {
    let (subject, counter) = instruction(effect)?;
    let action = if counter {
        ActionKind::TurnSourceFaceUpWithPlusOneCounter
    } else {
        ActionKind::TurnSourceFaceUp
    };
    Some(match subject {
        crate::FaceUpSubject::Source => source_action_program(action),
        crate::FaceUpSubject::Target => {
            crate::compiler_effects::target_action_program(action, ProgramKind::Resolution)
        }
    })
}

pub(super) fn hash_effect(
    hash: &mut vizier_core::CanonicalHasher,
    effect: &crate::EffectSpec,
) -> bool {
    let Some((subject, counter)) = instruction(effect) else {
        return false;
    };
    if subject == crate::FaceUpSubject::Target {
        hash.bytes(b"effect.turn-target-face-up.v1");
    } else {
        crate::semantic_tag::hash_extended_tag(
            hash,
            if counter {
                crate::semantic_tag::procedures::EFFECT_TURN_SOURCE_FACE_UP_WITH_PLUS_ONE_COUNTER
            } else {
                crate::semantic_tag::procedures::EFFECT_TURN_SOURCE_FACE_UP
            },
        );
    }
    true
}

fn source_action_program(action: ActionKind) -> Program {
    debug_assert_eq!(action.contract().inputs, &[ValueType::Target]);
    let source = Register::new(0, ValueType::Target);
    let mut required_capabilities =
        BTreeSet::from([Capability::TargetValidation, Capability::CoreAction(action)]);
    required_capabilities.extend(action.contract().required_capabilities.iter().copied());
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities,
        operations: vec![
            Operation::ValidateTarget {
                target: source,
                target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![source],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
