//! Tap followed by the existing one-shot controller-untap restriction.
use crate::{AbilitySpec, EffectRecipient, EffectSpec, ReplacementEffectSpec};
use vizier_rules::{ActionKind, Capability, Operation, Program, Register, ValueType};

pub(super) const MECHANIC: &str = "untap.tap_target_next_step_restriction";

pub(super) fn is_pair(effects: &[EffectSpec]) -> bool {
    matches!(
        effects,
        [
            EffectSpec::SetTapped {
                tapped: true,
                recipient: EffectRecipient::Target
            },
            EffectSpec::ReplacementEffect(ReplacementEffectSpec::UntapDuringControllersUntapStep {
                recipient: EffectRecipient::Target,
            })
        ]
    )
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if !is_pair(&spec.effects) || spec.duration.is_some() {
        return None;
    }
    let mut restriction = spec.clone();
    restriction.effects.remove(0);
    let mut program = crate::compiler_untap_step::lower_spec(&restriction)?;
    let target = *program.parameters.first()?;
    let tapped = Register::new(3, ValueType::Bool);
    // Keep validation and the canonical restriction program, adding only the
    // preceding tap. The restriction applies even when the object was tapped.
    program
        .required_capabilities
        .insert(Capability::CoreAction(ActionKind::SetObjectTapped));
    program.operations.splice(
        1..1,
        [
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: vec![target, tapped],
                continuation_slot: None,
                item_bound: 1,
            },
        ],
    );
    Some(program)
}

#[cfg(test)]
#[path = "compiler_tap_next_untap_tests.rs"]
pub(crate) mod tests;
