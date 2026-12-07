use vizier_rules::{
    IntegerComparison, Operation, ProgramKind, ProposalKind, QueryKind, SelectorKind, ValueType,
};

use crate::PermanentType;

use super::super::token::RulesTextErrorKind;
use super::ProgramDecoder;

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn conditional_additional_cost_damage(
        &self,
    ) -> Result<(PermanentType, i64), RulesTextErrorKind> {
        let [object, target] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "additional-cost object and damage target parameters",
            ));
        };
        if self.program.kind != ProgramKind::Resolution
            || !self.program.captures.is_empty()
            || object.value_type != ValueType::Object
            || target.value_type != ValueType::Target
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed additional-cost damage program",
            ));
        }
        let [
            Operation::ValidateTarget {
                target: validated_target,
                target_spec: 1,
            },
            Operation::AsObjectSet {
                out: objects,
                input: object_input,
            },
            Operation::ConstInt {
                out: type_mask,
                value: type_mask_value,
            },
            Operation::Select {
                out: matching,
                selector: SelectorKind::ObjectsInSetByCardType,
                inputs: select_inputs,
                maximum: 1,
            },
            Operation::Query {
                out: matching_count,
                kind: QueryKind::ObjectSetSize,
                inputs: count_inputs,
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CompareInt {
                out: condition,
                left,
                right,
                comparison: IntegerComparison::GreaterThan,
            },
            Operation::If {
                condition: if_condition,
                then_operations,
                else_operations,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "conditional additional-cost damage operations",
            ));
        };
        if validated_target != target
            || object_input != object
            || select_inputs.as_slice() != [*objects, *type_mask]
            || count_inputs.as_slice() != [*matching]
            || *left != *matching_count
            || *right != *zero
            || *condition != *if_condition
            || !else_operations.is_empty()
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "conditional additional-cost damage operands",
            ));
        }
        let [
            Operation::ConstInt {
                out: damage,
                value: amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: proposal_inputs,
            },
        ] = then_operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "conditional damage proposal",
            ));
        };
        if proposal_inputs.as_slice() != [*target, *damage]
            || *amount <= 0
            || condition.value_type != ValueType::Bool
            || type_mask.value_type != ValueType::Int
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "conditional damage proposal operands",
            ));
        }
        let permanent_type = PermanentType::ALL
            .into_iter()
            .find(|permanent_type| i64::from(permanent_type.runtime_bit()) == *type_mask_value)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "conditional additional-cost permanent type",
            ))?;
        Ok((permanent_type, *amount))
    }
}
