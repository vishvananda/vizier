use vizier_rules::{ActionKind, IntegerComparison, Operation, ProgramKind, Register, ValueType};

use crate::ManaKind;

use super::super::token::RulesTextErrorKind;
use super::{ProgramDecoder, decode_mana_kind};

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn mana_choices(
        &self,
    ) -> Result<Vec<Vec<ManaKind>>, RulesTextErrorKind> {
        let [player, resource] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "mana-choice player and discriminator parameters",
            ));
        };
        if self.program.kind != ProgramKind::ActivatedCost
            || player.value_type != ValueType::Player
            || resource.value_type != ValueType::Int
            || !self.program.captures.is_empty()
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed mana-choice ability program",
            ));
        }
        let Some((Operation::Return, mut operations)) = self.program.operations.split_last() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "mana-choice program return",
            ));
        };
        let mut choices = Vec::new();
        while !operations.is_empty() {
            let Some((
                Operation::ConstInt {
                    out: discriminator,
                    value,
                },
                rest,
            )) = operations.split_first()
            else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "mana-choice discriminator constant",
                ));
            };
            let Some((
                Operation::CompareInt {
                    out: condition,
                    left,
                    right,
                    comparison: IntegerComparison::Equal,
                },
                rest,
            )) = rest.split_first()
            else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "mana-choice discriminator comparison",
                ));
            };
            let Some((
                Operation::If {
                    condition: actual_condition,
                    then_operations,
                    else_operations,
                },
                rest,
            )) = rest.split_first()
            else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "mana-choice discriminator branch",
                ));
            };
            if !rest.is_empty()
                || discriminator.value_type != ValueType::Int
                || condition.value_type != ValueType::Bool
                || *left != *resource
                || *right != *discriminator
                || *actual_condition != *condition
            {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "mana-choice discriminator dataflow",
                ));
            }
            let choice = decode_mana_choice(then_operations, *player)?;
            if choice.first().copied().map(|kind| kind as i64) != Some(*value) {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "mana-choice discriminator value",
                ));
            }
            choices.push(choice);
            operations = else_operations;
        }
        if choices.len() < 2
            || choices
                .iter()
                .enumerate()
                .any(|(index, choice)| choices[..index].iter().any(|prior| prior == choice))
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "distinct mana-choice branches",
            ));
        }
        Ok(choices)
    }
}

fn decode_mana_choice(
    mut operations: &[Operation],
    player: Register,
) -> Result<Vec<ManaKind>, RulesTextErrorKind> {
    let mut choice = Vec::new();
    while !operations.is_empty() {
        let Some((Operation::ConstInt { out: color, value }, rest)) = operations.split_first()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "mana-choice color constant",
            ));
        };
        let Some((
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            rest,
        )) = rest.split_first()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "mana-choice amount constant",
            ));
        };
        let Some((
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            rest,
        )) = rest.split_first()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "mana-choice resource action",
            ));
        };
        if color.value_type != ValueType::Int
            || amount.value_type != ValueType::Int
            || inputs.as_slice() != [player, *color, *amount]
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "mana-choice resource operands",
            ));
        }
        choice.push(decode_mana_kind(*value)?);
        operations = rest;
    }
    if choice.is_empty() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "nonempty mana-choice branch",
        ));
    }
    Ok(choice)
}
