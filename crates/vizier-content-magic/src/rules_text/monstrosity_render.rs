//! Reconstruct the keyword action from its typed operands.
use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, NumberExpr, NumberVariable,
};
use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("monstrosity action");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let ([source, rest @ ..], operations) =
        (program.parameters.as_slice(), program.operations.as_slice())
    else {
        return Err(invalid());
    };
    if source.value_type != ValueType::Target
        || !program.captures.is_empty()
        || program.kind != ProgramKind::Resolution
        || ability.kind != AbilityKind::Activated
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let (amount, quantity, tail) = match (rest, operations) {
        ([], [Operation::ConstInt { out, value }, tail @ ..])
            if *value >= 0 && out.value_type == ValueType::Int =>
        {
            (NumberExpr::Constant(*value), *out, tail)
        }
        ([quantity], tail) if quantity.value_type == ValueType::Int => (
            NumberExpr::Variable(NumberVariable::ChosenX),
            *quantity,
            tail,
        ),
        _ => return Err(invalid()),
    };
    if !matches!(tail, [Operation::ApplyAction {kind: ActionKind::Monstrosity, inputs, continuation_slot: None, item_bound: 1}, Operation::Return] if inputs.as_slice() == [*source, quantity])
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Monstrosity ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: amount.clone(),
        style: NumberStyle::Digits,
    }));
    output.text(".");
    let mechanic = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .ok_or_else(invalid)?;
    if mechanic.external_id.ends_with(".reminder") {
        output.text(" (If this creature isn't monstrous, put ");
        if amount == NumberExpr::Constant(1) {
            output.text("a");
        } else {
            output.token(RulesTextToken::Number(NumberToken {
                expression: amount.clone(),
                style: NumberStyle::Word,
            }));
        }
        output.text(if amount == NumberExpr::Constant(1) {
            " +1/+1 counter"
        } else {
            " +1/+1 counters"
        });
        output.text(" on it and it becomes monstrous.)");
    }
    output.extend(activation_suffix(
        catalog,
        face,
        ability.activation.as_ref().ok_or_else(invalid)?,
    ));
    Ok(output.finish())
}
