use super::{ProgramDecoder, RulesTextErrorKind};
use vizier_rules::{ActionKind, Operation, Register};

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn continuous_effect_action_inputs(
        &self,
    ) -> Result<[Register; 2], RulesTextErrorKind> {
        let kind = if self.program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::AttachmentContinuousEffect,
                    ..
                }
            )
        }) {
            ActionKind::AttachmentContinuousEffect
        } else {
            ActionKind::CreateContinuousEffect
        };
        let [ability, duration] = self.unique_action(kind)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "continuous-effect ability and duration inputs",
            ));
        };
        Ok([*ability, *duration])
    }

    pub(in crate::rules_text) fn require_continuous_target_capture(
        &self,
        ability: &crate::AbilityDefinition,
        tag: u16,
    ) -> Result<(), RulesTextErrorKind> {
        if ability
            .traits
            .contains(&crate::AbilityTrait::UsesAttachedObject)
            && tag == 0
            && self.program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::AttachmentContinuousEffect,
                        ..
                    }
                )
            })
        {
            let capture_is_declared = ability.captures.iter().any(|capture| {
                capture.tag == tag
                    && capture.kind == vizier_rules::CaptureKind::LockedTarget
                    && capture.value_type == vizier_rules::ValueType::Target
            });
            let action_supplies_target = self.program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::AttachmentContinuousEffect,
                        ..
                    }
                )
            });
            if capture_is_declared && action_supplies_target {
                return Ok(());
            }
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "attached-object continuous-effect target capture",
            ));
        }
        self.require_capture(tag, vizier_rules::ValueType::Target)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::ProgramDecoder;
    use std::collections::BTreeSet;
    use vizier_rules::{
        ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
        Register, ValueType,
    };

    pub(crate) fn reads_duration_inputs_from_an_attached_effect_action() {
        let ability = Register::new(0, ValueType::Ability);
        let duration = Register::new(1, ValueType::Duration);
        let program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![ability],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([Capability::CoreAction(
                ActionKind::AttachmentContinuousEffect,
            )]),
            operations: vec![
                Operation::ConstDuration {
                    out: duration,
                    value: vizier_rules::DurationKind::UntilEndOfTurn,
                },
                Operation::ApplyAction {
                    kind: ActionKind::AttachmentContinuousEffect,
                    inputs: vec![ability, duration],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        };
        let decoder = ProgramDecoder::new(&program).expect("valid attached effect");
        assert_eq!(
            decoder
                .continuous_effect_action_inputs()
                .expect("duration inputs"),
            [ability, duration]
        );
    }
}
