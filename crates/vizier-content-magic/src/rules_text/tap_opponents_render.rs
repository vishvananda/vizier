//! Decode opponent-wide tapping from its bounded object-set program.
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, PermanentType};
use vizier_rules::{
    ActionKind, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, RegionKind, SelectorKind,
    ValueType,
};

use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("opponent creature tapping");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [source, controller] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ResolveRegion {
            out: region,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt { out: mask, value },
        Operation::Select {
            out: creatures,
            selector: SelectorKind::ObjectsInRegionByCardType,
            inputs: type_inputs,
            maximum: type_bound,
        },
        Operation::Select {
            out: opponents,
            selector: SelectorKind::ObjectsInSetControlledByOpponent,
            inputs: opponent_inputs,
            maximum: opponent_bound,
        },
        Operation::ConstBool {
            out: tapped,
            value: true,
        },
        Operation::ForEach {
            collection,
            item,
            maximum: iteration_bound,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let [
        Operation::AsTarget { out: target, input },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: action_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = operations.as_slice()
    else {
        return Err(invalid());
    };
    if source.value_type != ValueType::Object
        || controller.value_type != ValueType::Player
        || !program.captures.is_empty()
        || !ability.targets.is_empty()
        || *value != i64::from(PermanentType::Creature.runtime_bit())
        || type_inputs.as_slice() != [*region, *mask]
        || opponent_inputs.as_slice() != [*creatures, *controller]
        || *type_bound != MAXIMUM_BOUNDED_ITEMS
        || *opponent_bound != MAXIMUM_BOUNDED_ITEMS
        || collection != opponents
        || *iteration_bound != MAXIMUM_BOUNDED_ITEMS
        || input != item
        || action_inputs.as_slice() != [*target, *tapped]
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(
        "Tap all creatures your opponents control.".to_owned(),
    )])
}
