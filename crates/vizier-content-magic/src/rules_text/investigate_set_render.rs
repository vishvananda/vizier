//! Render a Clue followed by a snapshot set modifier and designation removal.
use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, PermanentType};
use vizier_rules::{
    ActionKind, Capability, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Program,
    ProgramKind, ProposalKind, RegionKind, Register, SelectorKind, ValueType,
};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(
        "ordered investigate and matching opponent-creature set effects",
    )
}

// Return the selected set and its controller only after checking the entire
// bounded selector chain. The register numbers are intentionally immaterial.
fn selection(operations: &[Operation]) -> Option<(Register, Register)> {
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
            inputs: region_inputs,
            maximum: first_max,
        },
        Operation::Select {
            out: opponents,
            selector: SelectorKind::ObjectsInSetControlledByOpponent,
            inputs: controller_inputs,
            maximum: second_max,
        },
    ] = operations
    else {
        return None;
    };
    if *value != i64::from(PermanentType::Creature.runtime_bit())
        || *first_max != MAXIMUM_BOUNDED_ITEMS
        || *second_max != MAXIMUM_BOUNDED_ITEMS
        || region_inputs.as_slice() != [*region, *mask]
    {
        return None;
    }
    let [selected_creatures, controller] = controller_inputs.as_slice() else {
        return None;
    };
    if *selected_creatures != *creatures || controller.value_type != ValueType::Player {
        return None;
    }
    Some((*opponents, *controller))
}

fn split(
    program: &Program,
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Program, RulesTextErrorKind> {
    if program.kind != ProgramKind::Resolution
        || ability.kind != AbilityKind::Spell
        || !ability.targets.is_empty()
        || ability.token_definitions.len() != 1
        || ability.programs.continuous.len() != 1
    {
        return Err(invalid());
    }
    let clue = catalog
        .token(ability.token_definitions[0])
        .ok_or_else(invalid)?;
    if !super::investigate_render::is_clue(catalog, clue) {
        return Err(invalid());
    }
    let [
        Operation::ConstInt { out: one, value: 1 },
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            inputs,
        },
        pump_region,
        pump_mask,
        pump_types,
        pump_controller,
        Operation::ForEach {
            collection: pump_set,
            maximum: pump_max,
            authority: IterationAuthority::FiniteCollection,
            ..
        },
        Operation::ForEach {
            collection: clear_set,
            item,
            maximum: clear_max,
            authority: IterationAuthority::FiniteCollection,
            operations: clear_ops,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let (pump_selection, pump_player) = selection(&[
        pump_region.clone(),
        pump_mask.clone(),
        pump_types.clone(),
        pump_controller.clone(),
    ])
    .ok_or_else(invalid)?;
    let [definition, token_player, count] = inputs.as_slice() else {
        return Err(invalid());
    };
    if definition.value_type != ValueType::Definition
        || !program.parameters.contains(definition)
        || !program.parameters.contains(&pump_player)
        || *token_player != pump_player
        || *count != *one
        || *pump_set != pump_selection
        || *clear_set != pump_selection
        || *pump_max != MAXIMUM_BOUNDED_ITEMS
        || *clear_max != MAXIMUM_BOUNDED_ITEMS
    {
        return Err(invalid());
    }
    let [
        Operation::AsTarget { out: target, input },
        Operation::ApplyAction {
            kind: ActionKind::RemoveSuspectedObject,
            inputs: action_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = clear_ops.as_slice()
    else {
        return Err(invalid());
    };
    if *input != *item || action_inputs.as_slice() != [*target] {
        return Err(invalid());
    }
    let mut pump = program.clone();
    pump.parameters.retain(|parameter| parameter != definition);
    pump.operations = program.operations[2..7].to_vec();
    pump.operations.push(Operation::Return);
    pump.required_capabilities
        .remove(&Capability::CreateTokenProposal);
    pump.required_capabilities
        .remove(&Capability::CoreAction(ActionKind::RemoveSuspectedObject));
    Ok(pump)
}

fn render_impl(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let pump = split(program, catalog, ability)?;
    let pump_text =
        super::action_render::render_object_set_pump_program(catalog, face, ability, &pump, false)?;
    let mut output = TokenBuilder::default();
    output.text("Investigate. ");
    output.extend(pump_text);
    output.text(" If any of them are suspected, they're no longer suspected.");
    if reminder {
        output.text(" (To investigate, create a Clue token. It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")");
    }
    Ok(output.finish())
}
pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_impl(catalog, face, ability, false)
}
pub(super) fn render_with_reminder(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_impl(catalog, face, ability, true)
}
