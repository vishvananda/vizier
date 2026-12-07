//! Render Domain spell effects from their typed count query and proposal.

use vizier_rules::{Operation, ProposalKind, QueryKind, ValueType};

use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};

use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("domain spell");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Spell
        || program.parameters.first().map(|r| r.value_type) != Some(ValueType::Player)
    {
        return Err(invalid());
    }
    let (targeted, operations) = match program.operations.as_slice() {
        [
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            tail @ ..,
        ] if *target == program.parameters[0] => (true, tail),
        operations => (false, operations),
    };
    let [
        Operation::Query {
            out: count,
            kind: QueryKind::ControlledBasicLandTypeCount,
            inputs,
        },
        Operation::ConstInt {
            out: multiplier,
            value,
        },
        Operation::CheckedMultiply {
            out: amount,
            left,
            right,
        },
        Operation::ProposeEvent {
            kind,
            inputs: proposal_inputs,
        },
        Operation::Return,
    ] = operations
    else {
        return Err(invalid());
    };
    if inputs.as_slice() != [program.parameters[0]]
        || proposal_inputs.as_slice() != [program.parameters[0], *amount]
        || left != count
        || right != multiplier
        || *value <= 0
    {
        return Err(invalid());
    }
    let text = match (targeted, kind) {
        (false, ProposalKind::LifeChange) => format!(
            "Domain — You gain {value} life for each basic land type among lands you control."
        ),
        (true, ProposalKind::Draw) if *value == 1 => {
            "Domain — Target player draws a card for each basic land type among lands they control."
                .to_owned()
        }
        _ => return Err(invalid()),
    };
    Ok(vec![RulesTextToken::Text(text)])
}
