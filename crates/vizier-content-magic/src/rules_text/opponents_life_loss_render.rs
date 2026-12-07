//! Decode the bounded each-opponent life-loss program and its source trigger.
use super::fragments::{TokenBuilder, object_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{Operation, ProposalKind, QueryKind, SelectorKind};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let value = decode_loss(program)?;
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    output.text(format!(
        " is put into a graveyard from the battlefield, each opponent loses {} life.",
        value
            .checked_neg()
            .ok_or(RulesTextErrorKind::InvalidProgramShape("life loss amount"))?
    ));
    Ok(output.finish())
}

pub(super) fn decode_loss(program: &vizier_rules::Program) -> Result<i64, RulesTextErrorKind> {
    let [controller] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "opponent loss controller",
        ));
    };
    let [
        Operation::ConstInt { out: loss, value },
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs,
            ..
        },
        Operation::ForEach {
            collection,
            item,
            operations,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "each opponent life loss",
        ));
    };
    let [
        Operation::Query {
            out: opponent,
            kind: QueryKind::PlayersAreOpponents,
            inputs: relation,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
    ] = operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape("opponent filter"));
    };
    if !inputs.is_empty()
        || collection != players
        || relation.as_slice() != [*controller, *item]
        || condition != opponent
        || !else_operations.is_empty()
        || *value > 0
        || !matches!(then_operations.as_slice(), [Operation::ProposeEvent { kind: ProposalKind::LifeChange, inputs }] if inputs.as_slice() == [*item, *loss])
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "opponent loss operands",
        ));
    }

    Ok(*value)
}
