use vizier_rules::{ActionKind, Operation, SelectorKind, ValueType};

use crate::counter_payment::CounterPaymentAmount;

use super::{ProgramDecoder, RulesTextErrorKind};

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn destroy_announced_targets(
        &self,
        expected_count: usize,
    ) -> Result<bool, RulesTextErrorKind> {
        let [ability] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "announced destruction ability",
            ));
        };
        let [
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargets,
                inputs: selection,
                maximum,
            },
            Operation::Select {
                out: objects,
                selector: SelectorKind::ObjectsFromTargets,
                inputs: conversion,
                maximum: object_maximum,
            },
            Operation::ConstBool {
                out: regeneration,
                value,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObjects,
                inputs: destruction,
                continuation_slot: None,
                item_bound,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "announced destruction operation",
            ));
        };
        if !self.program.captures.is_empty()
            || selection.as_slice() != [*ability]
            || conversion.as_slice() != [*targets]
            || destruction.as_slice() != [*objects, *regeneration]
            || usize::from(*maximum) != expected_count
            || maximum != object_maximum
            || maximum != item_bound
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "announced destruction bindings",
            ));
        }
        Ok(*value)
    }

    /// "Destroy target ... unless its controller pays life equal to its
    /// toughness. A creature destroyed this way can't be regenerated."
    pub(in crate::rules_text) fn destroy_target_unless_controller_pays_toughness_life(
        &self,
    ) -> Result<(), RulesTextErrorKind> {
        let [target] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one toughness life-payment target",
            ));
        };
        self.require_validated_target(*target)?;
        let (amount, tap, empty) = self.counter_payment()?;
        if amount != CounterPaymentAmount::TargetToughness || tap || empty {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "toughness life-payment without an unpaid mana policy",
            ));
        }
        Ok(())
    }

    pub(in crate::rules_text) fn destroy_target_list(
        &self,
        expected_count: usize,
    ) -> Result<bool, RulesTextErrorKind> {
        let targets = self
            .program
            .parameters
            .iter()
            .copied()
            .filter(|parameter| parameter.value_type == ValueType::Target)
            .collect::<Vec<_>>();
        if targets.len() != expected_count || self.program.parameters.len() != expected_count {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "destruction target list",
            ));
        }
        for (index, target) in targets.iter().copied().enumerate() {
            self.require_validated_target(target)?;
            let expected_spec = u32::try_from(index + 1).map_err(|_| {
                RulesTextErrorKind::InvalidProgramShape("destruction target specification")
            })?;
            if !self.program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::ValidateTarget {
                        target: actual,
                        target_spec,
                    } if *actual == target && *target_spec == expected_spec
                )
            }) {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "ordered destruction target specifications",
                ));
            }
        }
        let actions = self
            .program
            .operations
            .iter()
            .filter_map(|operation| match operation {
                Operation::ApplyAction {
                    kind: ActionKind::DestroyObject,
                    inputs,
                    continuation_slot: None,
                    item_bound: 1,
                } => Some(inputs.as_slice()),
                _ => None,
            })
            .collect::<Vec<_>>();
        if actions.len() != expected_count {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one destruction action per target",
            ));
        }
        let mut regeneration = None;
        for inputs in actions {
            let [target, allowed] = inputs else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "destruction target and regeneration policy",
                ));
            };
            if !targets.contains(target) {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "destruction target parameter",
                ));
            }
            let value = self.boolean(*allowed)?;
            if regeneration.is_some_and(|actual| actual != value) {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "shared destruction regeneration policy",
                ));
            }
            regeneration = Some(value);
        }
        regeneration.ok_or(RulesTextErrorKind::InvalidProgramShape(
            "destruction regeneration policy",
        ))
    }
}
