use vizier_rules::{
    ActionKind, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind, RegionKind,
    SelectorKind, ValueType,
};

use super::{ProgramDecoder, RulesTextErrorKind};
use crate::PermanentType;

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn tap_color_creatures(
        &self,
    ) -> Result<crate::ManaColor, RulesTextErrorKind> {
        let [source] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "tap color-creature source parameter",
            ));
        };
        let [
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: type_mask,
                value: type_value,
            },
            Operation::Select {
                out: creatures,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: type_inputs,
                maximum: type_maximum,
            },
            Operation::ConstInt {
                out: color_register,
                value: color_value,
            },
            Operation::Select {
                out: colored,
                selector: SelectorKind::ObjectsInSetWithColor,
                inputs: color_inputs,
                maximum: color_maximum,
            },
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ForEach {
                collection,
                item,
                maximum: iteration_maximum,
                authority: IterationAuthority::FiniteCollection,
                operations,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "tap color-creature program",
            ));
        };
        let [
            Operation::AsTarget { out: target, input },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: action_inputs,
                continuation_slot: None,
                item_bound: 1,
            },
        ] = operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "tap color-creature target conversion",
            ));
        };
        if self.program.kind != ProgramKind::Resolution
            || !self.program.captures.is_empty()
            || source.value_type != ValueType::Object
            || region.value_type != ValueType::Region
            || type_mask.value_type != ValueType::Int
            || creatures.value_type != ValueType::ObjectSet
            || color_register.value_type != ValueType::Int
            || colored.value_type != ValueType::ObjectSet
            || tapped.value_type != ValueType::Bool
            || *type_value != i64::from(PermanentType::Creature.runtime_bit())
            || type_inputs.as_slice() != [*region, *type_mask]
            || *type_maximum != MAXIMUM_BOUNDED_ITEMS
            || color_inputs.as_slice() != [*creatures, *color_register]
            || *color_maximum != MAXIMUM_BOUNDED_ITEMS
            || collection != colored
            || item.value_type != ValueType::Object
            || *iteration_maximum != MAXIMUM_BOUNDED_ITEMS
            || input != item
            || target.value_type != ValueType::Target
            || action_inputs.as_slice() != [*target, *tapped]
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed tap color-creature operands",
            ));
        }
        crate::ManaColor::ALL
            .into_iter()
            .find(|candidate| i64::from(candidate.runtime_bit()) == *color_value)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "tap color-creature color",
            ))
    }
}
