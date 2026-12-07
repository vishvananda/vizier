use vizier_rules::{
    ActionKind, CaptureKind, DurationKind, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation,
    ProgramKind, RegionKind, Register, SelectorKind, ValueType,
};

use super::{ProgramDecoder, RulesTextErrorKind};
use crate::{ManaColor, PermanentType};

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn untap_color_creatures(
        &self,
    ) -> Result<ManaColor, RulesTextErrorKind> {
        let [ability, player] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "untap color-creature parameters",
            ));
        };
        let (color, remaining) = self.untap_color_creatures_prefix(*player)?;
        if self.program.kind != ProgramKind::Resolution
            || !self.program.captures.is_empty()
            || ability.value_type != ValueType::Ability
            || !matches!(remaining, [Operation::Return])
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed untap color-creature operands",
            ));
        }
        Ok(color)
    }

    fn untap_color_creatures_prefix(
        &self,
        player: Register,
    ) -> Result<(ManaColor, &[Operation]), RulesTextErrorKind> {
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
                out: typed,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: type_inputs,
                maximum: type_maximum,
            },
            Operation::Select {
                out: controlled,
                selector: SelectorKind::ObjectsInSetControlledByPlayer,
                inputs: controller_inputs,
                maximum: controller_maximum,
            },
            Operation::ConstInt {
                out: color_value,
                value,
            },
            Operation::Select {
                out: colored,
                selector: SelectorKind::ObjectsInSetWithColor,
                inputs: color_inputs,
                maximum: color_maximum,
            },
            Operation::ConstBool {
                out: tapped,
                value: false,
            },
            Operation::ForEach {
                collection,
                item,
                maximum,
                authority: IterationAuthority::FiniteCollection,
                operations: nested_operations,
            },
            remaining @ ..,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "untap color-creature program",
            ));
        };
        let [
            Operation::AsTarget { out: target, input },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: tapped_inputs,
                continuation_slot: None,
                item_bound: 1,
            },
        ] = nested_operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "untap color-creature action",
            ));
        };
        if player.value_type != ValueType::Player
            || region.value_type != ValueType::Region
            || type_mask.value_type != ValueType::Int
            || typed.value_type != ValueType::ObjectSet
            || controlled.value_type != ValueType::ObjectSet
            || color_value.value_type != ValueType::Int
            || colored.value_type != ValueType::ObjectSet
            || tapped.value_type != ValueType::Bool
            || *type_value != i64::from(PermanentType::Creature.runtime_bit())
            || type_inputs.as_slice() != [*region, *type_mask]
            || *type_maximum != MAXIMUM_BOUNDED_ITEMS
            || controller_inputs.as_slice() != [*typed, player]
            || *controller_maximum != MAXIMUM_BOUNDED_ITEMS
            || color_inputs.as_slice() != [*controlled, *color_value]
            || *color_maximum != MAXIMUM_BOUNDED_ITEMS
            || collection != colored
            || item.value_type != ValueType::Object
            || *maximum != MAXIMUM_BOUNDED_ITEMS
            || input != item
            || target.value_type != ValueType::Target
            || tapped_inputs.as_slice() != [*target, *tapped]
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed untap color-creature operands",
            ));
        }
        let color = ManaColor::ALL
            .into_iter()
            .find(|candidate| i64::from(candidate.runtime_bit()) == *value)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "untap color-creature color",
            ))?;
        Ok((color, remaining))
    }

    pub(in crate::rules_text) fn delayed_combat_block(
        &self,
    ) -> Result<Option<ManaColor>, RulesTextErrorKind> {
        let (source, ability, color, operations) = match self.program.parameters.as_slice() {
            [source, ability] => (source, ability, None, self.program.operations.as_slice()),
            [source, ability, player] => {
                let (color, remaining) = self.untap_color_creatures_prefix(*player)?;
                (source, ability, Some(color), remaining)
            }
            _ => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "delayed block source and ability parameters",
                ));
            }
        };
        let [
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::AsTarget {
                out: subject,
                input,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateDelayedTriggeredAbility,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = operations
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "delayed block resolution program",
            ));
        };
        if self.program.kind != ProgramKind::Resolution
            || !self.has_source_pump_captures()
            || source.value_type != ValueType::Object
            || ability.value_type != ValueType::Ability
            || duration.value_type != ValueType::Duration
            || subject.value_type != ValueType::Target
            || input != source
            || inputs.as_slice() != [*ability, *subject, *duration]
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed delayed block operands",
            ));
        }
        Ok(color)
    }

    fn has_source_pump_captures(&self) -> bool {
        let captures = self.program.captures.as_slice();
        captures.len() == 3
            && captures[0].kind == CaptureKind::SourceAtCreation
            && captures[0].value_type == ValueType::Object
            && captures[0].tag == 0
            && captures[1].kind == CaptureKind::ChosenValue
            && captures[1].value_type == ValueType::Int
            && captures[1].tag == 1
            && captures[2].kind == CaptureKind::ChosenValue
            && captures[2].value_type == ValueType::Int
            && captures[2].tag == 2
    }

    pub(in crate::rules_text) fn source_pump(&self) -> Result<(), RulesTextErrorKind> {
        let [source, ability] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source pump parameters",
            ));
        };
        let [
            Operation::ConstInt {
                out: power,
                value: 0,
            },
            Operation::ConstInt {
                out: toughness,
                value: 1,
            },
            Operation::Capture {
                capture_tag: 0,
                value: captured_source,
            },
            Operation::Capture {
                capture_tag: 1,
                value: captured_power,
            },
            Operation::Capture {
                capture_tag: 2,
                value: captured_toughness,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source pump resolution program",
            ));
        };
        if self.program.kind != ProgramKind::TriggerResolution
            || source.value_type != ValueType::Object
            || ability.value_type != ValueType::Ability
            || power.value_type != ValueType::Int
            || toughness.value_type != ValueType::Int
            || duration.value_type != ValueType::Duration
            || captured_source != source
            || captured_power != power
            || captured_toughness != toughness
            || inputs.as_slice() != [*ability, *duration]
            || !self.has_source_pump_captures()
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed source pump operands",
            ));
        }
        Ok(())
    }
}
