//! Render validated participants and the optional maximum difference.

use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TargetPredicate};
use vizier_rules::{ActionKind, Operation, ProgramKind};

use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::misc_render::resolution_program;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("life exchange with one target");
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let two_targets = match (target.minimum, target.maximum) {
        (1, 1) => false,
        (2, 2) if target.distinct && target.predicate == TargetPredicate::Player => true,
        _ => return Err(invalid()),
    };
    let target_wording = match target.predicate {
        TargetPredicate::Player => "target player",
        TargetPredicate::OpponentPlayer => "target opponent",
        _ => return Err(invalid()),
    };
    let program = resolution_program(catalog, ability)?;
    let [first, second] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let validate = |target| Operation::ValidateTarget {
        target,
        target_spec: 1,
    };
    let tail = program
        .operations
        .strip_prefix(&[validate(*first)])
        .ok_or_else(invalid)?;
    let (tail, participants) = if two_targets {
        (
            tail.strip_prefix(&[validate(*second)])
                .ok_or_else(invalid)?,
            [*first, *second],
        )
    } else {
        (tail, [*second, *first])
    };
    let [
        Operation::ConstInt { out: limit, value },
        Operation::ApplyAction {
            kind: ActionKind::ExchangeLifeTotals,
            inputs,
            item_bound: 2,
            continuation_slot: None,
        },
        Operation::Return,
    ] = tail
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::Resolution
        || inputs.as_slice() != [participants[0], participants[1], *limit]
        || (two_targets && *value != -1)
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    match *value {
        -1 if two_targets => output.text("Two target players exchange life totals."),
        -1 => output.text(format!("Exchange life totals with {target_wording}.")),
        bound if bound >= 0 => output.text(format!(
            "If the difference between your life total and {target_wording}'s life total is {bound} or less, exchange life totals with that player."
        )),
        _ => return Err(invalid()),
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
