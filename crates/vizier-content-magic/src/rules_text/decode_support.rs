use vizier_rules::{
    ActionKind, CapturedRuleKind, DurationKind, Operation, ProgramKind, ProposalKind, QueryKind,
    RegionKind, Register, ValueType,
};

use crate::{AbilityZone, BasicLandType, ManaColor, ManaKind, NumberExpr, PermanentType};

use super::decode::ProgramDecoder;
use super::token::RulesTextErrorKind;

pub(super) fn foreach_damage_amount(
    operations: &[Operation],
    recipient: Register,
) -> Option<Register> {
    let [
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs,
        },
    ] = operations
    else {
        return None;
    };
    let [actual_recipient, amount] = inputs.as_slice() else {
        return None;
    };
    (*actual_recipient == recipient).then_some(*amount)
}

pub(super) fn operations_contain_action(operations: &[Operation], expected: ActionKind) -> bool {
    operations.iter().any(|operation| match operation {
        Operation::ApplyAction { kind, .. } => *kind == expected,
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => {
            operations_contain_action(then_operations, expected)
                || operations_contain_action(else_operations, expected)
        }
        Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
            operations_contain_action(operations, expected)
        }
        _ => false,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DecodedMana {
    pub(super) kind: Option<ManaKind>,
    pub(super) amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DecodedDestroyObjects {
    pub(super) selector: DecodedDestroySelector,
    pub(super) regeneration_allowed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum DecodedDestroySelector {
    PermanentTypes(Vec<PermanentType>),
    PermanentTypesAtMostManaValue(Vec<PermanentType>, u32),
    PermanentTypesWithSubtypes(Vec<PermanentType>, Vec<String>),
    PermanentSubtypes(Vec<String>),
    PermanentSubtypesTappedForAbilityThisTurn(Vec<String>),
    PermanentTypesWithoutColor(Vec<PermanentType>, ManaColor),
    BasicLandTypes(Vec<BasicLandType>),
    PermanentColor(ManaColor),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DecodedCounterChange {
    pub(super) counter: crate::CounterKind,
    pub(super) amount: Option<NumberExpr>,
    pub(super) maximum_total: Option<i64>,
    pub(super) history_count: bool,
    pub(super) target_mana_value: bool,
}

pub(super) fn decode_mana_kind(value: i64) -> Result<ManaKind, RulesTextErrorKind> {
    match value {
        0 => Ok(ManaKind::White),
        1 => Ok(ManaKind::Blue),
        2 => Ok(ManaKind::Black),
        3 => Ok(ManaKind::Red),
        4 => Ok(ManaKind::Green),
        5 => Ok(ManaKind::Colorless),
        _ => Err(RulesTextErrorKind::InvalidProgramShape(
            "registered mana-kind tag",
        )),
    }
}

pub(super) const fn region_zone(kind: RegionKind) -> AbilityZone {
    match kind {
        RegionKind::Library => AbilityZone::Library,
        RegionKind::Hand => AbilityZone::Hand,
        RegionKind::Battlefield => AbilityZone::Battlefield,
        RegionKind::Graveyard => AbilityZone::Graveyard,
        RegionKind::Stack => AbilityZone::Stack,
        RegionKind::Exile => AbilityZone::Exile,
        RegionKind::Command => AbilityZone::Command,
        RegionKind::Ante => AbilityZone::Ante,
    }
}

impl ProgramDecoder<'_> {
    pub(super) fn targeted_power_exchange(&self) -> Result<(), RulesTextErrorKind> {
        let [source, target] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source object and creature target parameters",
            ));
        };
        if source.value_type != ValueType::Object || target.value_type != ValueType::Target {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed source object and creature target parameters",
            ));
        }
        // Retain source-blind readability of already-published cardpacks. New
        // compilation emits the explicit-source, ordered shape below; rebuilding
        // these immutable artifacts belongs to publication.
        if let [
            Operation::ValidateTarget {
                target: validated,
                target_spec: 1,
            },
            Operation::AsTarget {
                out: source_target,
                input: source_input,
            },
            Operation::Query {
                out: source_power,
                kind: QueryKind::TargetPower,
                inputs: source_inputs,
            },
            Operation::Query {
                out: target_power,
                kind: QueryKind::TargetPower,
                inputs: target_inputs,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: first_damage,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: second_damage,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        {
            return (self.program.kind == ProgramKind::Resolution
                && self.program.captures.is_empty()
                && validated == target
                && source_input == source
                && source_inputs.as_slice() == [*source_target]
                && target_inputs.as_slice() == [*target]
                && first_damage.as_slice() == [*target, *source_power]
                && second_damage.as_slice() == [*source_target, *target_power])
            .then_some(())
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "legacy power exchange operands",
            ));
        }
        let [
            Operation::ValidateTarget {
                target: validated,
                target_spec: 1,
            },
            Operation::AsTarget {
                out: source_target,
                input: source_input,
            },
            Operation::Query {
                out: source_power,
                kind: QueryKind::ObjectPower,
                inputs: source_inputs,
            },
            Operation::Capture {
                capture_tag: vizier_rules::DAMAGE_SOURCE_CAPTURE,
                value: first_source,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: first_damage,
            },
            Operation::Query {
                out: target_power,
                kind: QueryKind::TargetPower,
                inputs: target_inputs,
            },
            Operation::Query {
                out: target_object,
                kind: QueryKind::TargetObject,
                inputs: object_inputs,
            },
            Operation::Capture {
                capture_tag: vizier_rules::DAMAGE_SOURCE_CAPTURE,
                value: second_source,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: second_damage,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source and target power exchange program",
            ));
        };
        if self.program.kind != ProgramKind::Resolution
            || self.program.captures.as_slice()
                != [vizier_rules::CaptureSpec {
                    tag: vizier_rules::DAMAGE_SOURCE_CAPTURE,
                    kind: vizier_rules::CaptureKind::SourceAtCreation,
                    value_type: ValueType::Object,
                }]
            || validated != target
            || source_input != source
            || first_source != source
            || second_source != target_object
            || object_inputs.as_slice() != [*target]
            || source_inputs.as_slice() != [*source]
            || target_inputs.as_slice() != [*target]
            || first_damage.as_slice() != [*target, *source_power]
            || second_damage.as_slice() != [*source_target, *target_power]
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source and target power exchange operands",
            ));
        }
        Ok(())
    }

    pub(super) fn source_damage_recovery_prohibition(&self) -> Result<(), RulesTextErrorKind> {
        let [subject, ability] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "rule-effect subject and ability parameters",
            ));
        };
        if self.program.kind != ProgramKind::Resolution
            || !self.program.captures.is_empty()
            || subject.value_type != ValueType::Target
            || ability.value_type != ValueType::Ability
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed rule-effect parameters",
            ));
        }
        let [
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ConstCapturedRule {
                out: rule,
                value: CapturedRuleKind::CantRegenerateDamagedBySource,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateRuleEffect,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source damage recovery prohibition program",
            ));
        };
        (inputs.as_slice() == [*rule, *subject, *duration])
            .then_some(())
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "source damage recovery prohibition operands",
            ))
    }
}
