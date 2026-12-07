//! Decode the recorded-color query and its no-choice guard before rendering.

use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, ManaColor};
use vizier_rules::{ActionKind, IntegerComparison, Operation, ProgramKind, QueryKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("recorded-color mana ability");
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [player, source] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::Query {
            out: color,
            kind: QueryKind::ObjectChosenColor,
            inputs,
        },
        Operation::ConstInt { out: absent, value },
        Operation::CompareInt {
            out: chosen,
            left,
            right,
            comparison: IntegerComparison::NotEqual,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let [
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::AddResource,
            inputs: mana_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = then_operations.as_slice()
    else {
        return Err(invalid());
    };
    if ability.kind != AbilityKind::Activated
        || !activation.is_mana_ability
        || !activation.mana_kind_choices.is_empty()
        || program.kind != ProgramKind::ActivatedCost
        || !program.captures.is_empty()
        || player.value_type != ValueType::Player
        || source.value_type != ValueType::Object
        || color.value_type != ValueType::Int
        || absent.value_type != ValueType::Int
        || chosen.value_type != ValueType::Bool
        || amount.value_type != ValueType::Int
        || inputs.as_slice() != [*source]
        || *value != ManaColor::Colorless as i64
        || left != color
        || right != absent
        || condition != chosen
        || mana_inputs.as_slice() != [*player, *color, *amount]
        || !else_operations.is_empty()
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Add one mana of the chosen color.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}
