//! Render a power-bounded destruction followed by its supported spell rider.

use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};
use vizier_rules::{
    ActionKind, Operation, Program, ProgramKind, ProposalKind, RegionKind, ValueType,
};

use super::fragments::{TokenBuilder, target_phrase};
use super::misc_render::resolution_program;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) const DESTROY_THEN_INVESTIGATE: &str = "object.power_destroy_then_investigate";

pub(super) fn render_investigate(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    let regeneration_allowed = validate_destroy_then_clue(program, ability)?;
    let mut output = TokenBuilder::default();
    append_destroy_target(&mut output, catalog, ability, regeneration_allowed)?;
    output.text("Investigate.");
    super::investigate_render::append_clue_reminder(&mut output, ability)?;
    Ok(output.finish())
}

pub(super) fn render_destroy_then_scry(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    let (count, regeneration_allowed) = validate_destroy_then_scry(program, ability)?;
    let mut output = TokenBuilder::default();
    append_destroy_target(&mut output, catalog, ability, regeneration_allowed)?;
    output.text(format!("Scry {count}."));
    Ok(output.finish())
}

fn append_destroy_target(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    regeneration_allowed: bool,
) -> Result<(), RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one power-bounded destruction target",
        ));
    };
    output.text("Destroy target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(".");
    if !regeneration_allowed {
        output.text(" It can't be regenerated.");
    }
    output.text("\n");
    Ok(())
}

fn validate_destroy_then_clue(
    program: &Program,
    ability: &AbilityDefinition,
) -> Result<bool, RulesTextErrorKind> {
    let [target, definition, controller] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "destroy and Clue parameters",
        ));
    };
    if ability.kind != AbilityKind::Spell
        || ability.targets.len() != 1
        || program.kind != ProgramKind::Resolution
        || !program.captures.is_empty()
        || target.value_type != ValueType::Target
        || definition.value_type != ValueType::Definition
        || controller.value_type != ValueType::Player
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "typed destroy and Clue spell",
        ));
    }
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ConstBool {
            out: regeneration,
            value: regeneration_allowed,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs: destroy_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ConstInt { out: one, value: 1 },
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            inputs: create_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "destroy then create one Clue",
        ));
    };
    if validated != target
        || destroy_inputs.as_slice() != [*target, *regeneration]
        || create_inputs.as_slice() != [*definition, *controller, *one]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "destroy and Clue operation operands",
        ));
    }
    Ok(*regeneration_allowed)
}

fn validate_destroy_then_scry(
    program: &Program,
    ability: &AbilityDefinition,
) -> Result<(u16, bool), RulesTextErrorKind> {
    let [target, controller] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "destroy and scry parameters",
        ));
    };
    if ability.kind != AbilityKind::Spell
        || ability.targets.len() != 1
        || program.kind != ProgramKind::Resolution
        || !program.captures.is_empty()
        || target.value_type != ValueType::Target
        || controller.value_type != ValueType::Player
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "typed destroy and scry spell",
        ));
    }
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ConstBool {
            out: regeneration,
            value: regeneration_allowed,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs: destroy_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(owner),
        },
        Operation::ConstInt { out: amount, value },
        Operation::ApplyAction {
            kind: ActionKind::InspectLibraryTop,
            inputs: inspect_inputs,
            continuation_slot: None,
            item_bound: inspect_bound,
        },
        Operation::ApplyAction {
            kind: ActionKind::ReorderRegionTop,
            inputs: scry_inputs,
            continuation_slot: Some(0),
            item_bound,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "destroy then scry operation sequence",
        ));
    };
    let count = u16::try_from(*value)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("bounded scry count"))?;
    if validated != target
        || destroy_inputs.as_slice() != [*target, *regeneration]
        || owner != controller
        || inspect_inputs.as_slice() != [*controller, *controller, *amount]
        || inspect_bound != &count
        || scry_inputs.as_slice() != [*controller, *library, *amount, *library]
        || count == 0
        || item_bound != &count
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "destroy and scry operation operands",
        ));
    }
    Ok((count, *regeneration_allowed))
}
