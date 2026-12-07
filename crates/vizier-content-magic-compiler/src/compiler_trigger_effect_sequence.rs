//! Sequence independent typed trigger effects through their established lowering owners.
use crate::{AbilitySpec, EffectSpec};
use vizier_rules::{Operation, Program, Register, ValueType};

#[path = "compiler_trigger_effect_sequence_attached_copy.rs"]
mod attached_copy;

/// Whether a parsed trigger body is a pair this owner sequences. Parsers that
/// join sentences admit only these, so every admitted pair has a lowering.
pub(crate) fn sequences(
    targets: &[crate::TargetSpec],
    effects: &[EffectSpec],
    duration: Option<&crate::EffectDuration>,
) -> bool {
    // These pairs have no declared targets or values shared between instructions.
    targets.is_empty()
        && duration.is_none()
        && matches!(
            effects,
            [
                EffectSpec::SacrificeBoundObject,
                EffectSpec::CreateToken { .. }
            ] | [
                EffectSpec::SetTapped {
                    tapped: true,
                    recipient: crate::EffectRecipient::AttachedObject,
                },
                EffectSpec::CreateToken { .. }
            ] | [
                EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters { .. }),
                EffectSpec::ReorderRegionTop { .. }
            ] | [
                EffectSpec::OpponentDamage { .. },
                EffectSpec::Primitive(crate::EffectPrimitive::LifeGain { .. })
            ] | [
                EffectSpec::Primitive(crate::EffectPrimitive::LifeGain { .. }),
                EffectSpec::CreateToken { .. }
            ] | [
                EffectSpec::CreateToken {
                    count: crate::ResolutionNumberExpression::Constant(1),
                    token: crate::TokenSpec {
                        copy_target: true,
                        ..
                    },
                },
                EffectSpec::WinIfArtifactNameGroupAtLeast { .. }
            ]
        )
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if let Some(program) = attached_copy::lower(spec) {
        return Some(program);
    }
    if !sequences(&spec.targets, &spec.effects, spec.duration.as_ref()) {
        return None;
    }
    let [first, second] = spec.effects.as_slice() else {
        return None;
    };
    let mut one = spec.clone();
    one.effects = vec![first.clone()];
    let attached = attached_instruction(first);
    let attached_instruction = attached.is_some();
    let mut primary = attached.or_else(|| crate::compiler::lower_one_effect_spec(&one))?;
    one.effects = vec![second.clone()];
    let mut tail = crate::compiler::lower_one_effect_spec(&one)?;
    if (!attached_instruction && !primary.captures.is_empty())
        || tail.captures.iter().any(|capture| {
            capture.kind != vizier_rules::CaptureKind::ControllerAtCreation
                || capture.value_type != ValueType::Player
        })
    {
        return None;
    }
    let controller = tail
        .parameters
        .iter()
        .find(|p| p.value_type == ValueType::Player)?;
    if tail.parameters.iter().any(|p| {
        !matches!(
            p.value_type,
            ValueType::Player | ValueType::Ability | ValueType::Definition
        )
    }) {
        return None;
    }
    let next = crate::compiler::spell_cantrip::next_register_index(&primary)?;
    crate::compiler::spell_cantrip::next_register_index(&tail)?.checked_add(next)?;
    let player = if let Some(player) = primary
        .parameters
        .iter()
        .find(|p| p.value_type == ValueType::Player)
    {
        *player
    } else {
        let player = Register::new(next, ValueType::Player);
        primary.parameters.push(player);
        player
    };
    let offset = next.checked_add(1)?;
    if tail.captures.iter().any(|capture| {
        primary
            .captures
            .iter()
            .any(|other| other.tag == capture.tag)
    }) {
        return None;
    }
    primary.captures.extend(tail.captures.iter().copied());
    let old_controller = *controller;
    for parameter in tail
        .parameters
        .iter()
        .filter(|p| matches!(p.value_type, ValueType::Ability | ValueType::Definition))
    {
        primary.parameters.push(Register::new(
            parameter.index + offset,
            parameter.value_type,
        ));
    }
    crate::compiler_program_remap::operations(
        &mut tail.operations,
        &|register| {
            if register == old_controller {
                player
            } else {
                Register::new(register.index + offset, register.value_type)
            }
        },
        0,
    );
    if primary.operations.pop()? != Operation::Return {
        return None;
    }
    primary.operations.extend(tail.operations);
    primary
        .required_capabilities
        .extend(tail.required_capabilities);
    Some(primary)
}

/// Read the current attachment from the Aura's information reference. An absent
/// attachment invalidates only that instruction; independent effects still run.
fn attached_instruction(effect: &EffectSpec) -> Option<Program> {
    use std::collections::BTreeSet;
    use vizier_rules::{ActionKind, Capability, CaptureKind, CaptureSpec, QueryKind};
    let kind = match effect {
        EffectSpec::SacrificeBoundObject => ActionKind::SacrificeObject,
        EffectSpec::SetTapped {
            tapped: true,
            recipient: crate::EffectRecipient::AttachedObject,
        } => ActionKind::SetObjectTapped,
        _ => return None,
    };
    let source = Register::new(0, ValueType::Object);
    let attached = Register::new(1, ValueType::Object);
    let target = Register::new(2, ValueType::Target);
    let mut operations = vec![
        Operation::Capture {
            capture_tag: 0,
            value: source,
        },
        Operation::Query {
            out: attached,
            kind: QueryKind::AttachedObject,
            inputs: vec![source],
        },
        Operation::AsTarget {
            out: target,
            input: attached,
        },
    ];
    let mut inputs = vec![target];
    if kind == ActionKind::SetObjectTapped {
        let tapped = Register::new(3, ValueType::Bool);
        operations.push(Operation::ConstBool {
            out: tapped,
            value: true,
        });
        inputs.push(tapped);
    }
    operations.extend([
        Operation::ApplyAction {
            kind,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: vizier_rules::ProgramKind::TriggerResolution,
        parameters: vec![source],
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CoreAction(kind),
        ]),
        operations,
    })
}
