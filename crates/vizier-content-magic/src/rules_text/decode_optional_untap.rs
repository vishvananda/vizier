use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

use super::ProgramDecoder;
use crate::rules_text::RulesTextErrorKind;

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn may_untap_target_and_source(
        &self,
    ) -> Result<(), RulesTextErrorKind> {
        let [player, target, source] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "optional untap player and targets",
            ));
        };
        let [
            Operation::ValidateTarget {
                target: validated_target,
                target_spec: 1,
            },
            Operation::AsTarget {
                out: source_target,
                input: converted_source,
            },
            Operation::ConstBool {
                out: untapped,
                value: false,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: target_inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: source_inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "optional untap target and source program",
            ));
        };
        if self.program.kind != ProgramKind::TriggerResolution
            || player.value_type != ValueType::Player
            || target.value_type != ValueType::Target
            || source.value_type != ValueType::Object
            || source_target.value_type != ValueType::Target
            || validated_target != target
            || converted_source != source
            || target_inputs.as_slice() != [*target, *untapped]
            || source_inputs.as_slice() != [*source_target, *untapped]
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "optional untap target and source operands",
            ));
        }
        Ok(())
    }
}
