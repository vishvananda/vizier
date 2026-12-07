//! One decoder for the canonical optional target-to-owner-hand action.
use super::token::RulesTextErrorKind;
use crate::{AbilityDefinition, DefinitionCatalog};
use vizier_rules::{ActionKind, Operation, QueryKind, RegionKind, ValueType};

pub(super) fn validate(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("optional target move");
    let program = catalog
        .program(ability.programs.resolution.ok_or_else(invalid)?)
        .ok_or_else(invalid)?;
    let [target_register, controller] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::Query {
            out: owner,
            kind: QueryKind::Owner,
            inputs: owner_inputs,
        },
        Operation::ResolveRegion {
            out: hand,
            kind: RegionKind::Hand,
            owner: Some(hand_owner),
        },
        Operation::ApplyAction {
            kind: ActionKind::MayMoveObject,
            inputs,
            continuation_slot: Some(0),
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if target_register.value_type != ValueType::Target
        || controller.value_type != ValueType::Player
        || validated != target_register
        || owner_inputs.as_slice() != [*target_register]
        || owner != hand_owner
        || inputs.as_slice() != [*controller, *target_register, *hand, *owner]
        || !program.captures.is_empty()
    {
        return Err(invalid());
    }
    Ok(())
}
