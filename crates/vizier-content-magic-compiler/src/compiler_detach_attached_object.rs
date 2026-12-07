use crate::{AbilityKind, EffectSpec};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind};

pub(super) fn lower_effect(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    (kind == AbilityKind::Triggered && matches!(effect, EffectSpec::DetachAttachedObject)).then(
        || Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: [Capability::CoreAction(ActionKind::DetachAttachedObject)]
                .into(),
            operations: vec![
                Operation::ApplyAction {
                    kind: ActionKind::DetachAttachedObject,
                    inputs: Vec::new(),
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        },
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::lower_effect;
    use crate::{AbilityKind, EffectSpec};

    pub(crate) fn attached_detach_is_a_trigger_resolution_action() {
        let program = lower_effect(&EffectSpec::DetachAttachedObject, AbilityKind::Triggered)
            .expect("trigger detach lowering");
        assert_eq!(program.kind, vizier_rules::ProgramKind::TriggerResolution);
        assert!(matches!(
            program.operations.as_slice(),
            [
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::DetachAttachedObject,
                    inputs,
                    ..
                },
                vizier_rules::Operation::Return,
            ] if inputs.is_empty()
        ));
        assert!(lower_effect(&EffectSpec::DetachAttachedObject, AbilityKind::Activated).is_none());
    }
}
