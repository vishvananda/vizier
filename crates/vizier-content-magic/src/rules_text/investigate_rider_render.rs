//! Render a spell's typed primary effect followed by its Clue creation.

use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{Operation, Program, ProposalKind, ValueType};

use super::action_render::{render_destroy_with_decoder, render_pump};
use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::investigate_render::is_clue;
use super::misc_render::{TokenQuantity, append_token_creation, resolution_program};
use super::token::RulesTextErrorKind;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<super::token::RulesTextToken>, RulesTextErrorKind> {
    let primary = primary_program(resolution_program(catalog, ability)?, catalog, ability)?;
    let decoder = ProgramDecoder::new(&primary)?;
    let mut output = TokenBuilder::default();
    if render_tap_restriction(catalog, ability, &decoder, &mut output)?
        || render_primary_token(catalog, face, ability, &decoder, &mut output)?
        || render_destruction(catalog, face, ability, &decoder, &mut output)?
        || render_pump_effect(catalog, face, ability, &primary, &mut output)?
        || render_tap_group(catalog, face, ability, &primary, &mut output)?
    {
        output.text("\nInvestigate.");
        append_clue_reminder(catalog, ability, &mut output)?;
        return Ok(output.finish());
    }
    Err(RulesTextErrorKind::InvalidProgramShape(
        "supported primary spell followed by Investigate",
    ))
}

fn primary_program(
    program: &Program,
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Program, RulesTextErrorKind> {
    let Some(clue_id) = ability.token_definitions.last() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "registered final Clue token definition",
        ));
    };
    let clue = catalog
        .token(*clue_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered final Clue token definition",
        ))?;
    if !is_clue(catalog, clue) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "final token definition is a Clue",
        ));
    }
    let operation_count = program.operations.len();
    let suffix = operation_count
        .checked_sub(3)
        .and_then(|start| program.operations.get(start..))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "trailing Clue proposal program shape",
        ))?;
    let [
        Operation::ConstInt { out: one, value: 1 },
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            inputs,
        },
        Operation::Return,
    ] = suffix
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "trailing Clue proposal program shape",
        ));
    };
    let [definition, controller, count] = inputs.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "trailing Clue proposal operands",
        ));
    };
    if *count != *one {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "trailing Clue proposal count register",
        ));
    }
    if definition.value_type != ValueType::Definition {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "trailing Clue definition register",
        ));
    }
    if controller.value_type != ValueType::Player {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "trailing Clue controller register",
        ));
    }
    if program
        .parameters
        .iter()
        .filter(|parameter| parameter.value_type == ValueType::Definition)
        .count()
        != ability.token_definitions.len()
        || program
            .parameters
            .iter()
            .rev()
            .find(|parameter| parameter.value_type == ValueType::Definition)
            != Some(definition)
        || !program.parameters.contains(controller)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "registered Clue definition parameter",
        ));
    }
    let mut primary = program.clone();
    primary.operations.truncate(operation_count - 3);
    primary.operations.push(Operation::Return);
    primary
        .parameters
        .retain(|parameter| parameter != definition);
    Ok(primary)
}

fn render_primary_token(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
    output: &mut TokenBuilder,
) -> Result<bool, RulesTextErrorKind> {
    let tokens = ability
        .token_definitions
        .iter()
        .filter_map(|id| catalog.token(*id))
        .filter(|token| !is_clue(catalog, token))
        .collect::<Vec<_>>();
    let [token] = tokens.as_slice() else {
        return Ok(false);
    };
    let Ok(crate::ResolutionNumberExpression::Constant(count)) = decoder.create_token_count()
    else {
        return Ok(false);
    };
    if append_token_creation(
        output,
        catalog,
        face,
        TokenQuantity::Fixed(count),
        token,
        true,
        true,
    )? {
        output.text(".");
    }
    Ok(true)
}

fn render_destruction(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
    output: &mut TokenBuilder,
) -> Result<bool, RulesTextErrorKind> {
    let Ok(regeneration_allowed) = decoder.destroy_target() else {
        return Ok(false);
    };
    output.extend(render_destroy_with_decoder(
        catalog,
        face,
        ability,
        regeneration_allowed,
        decoder,
    )?);
    Ok(true)
}

fn render_pump_effect(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    primary: &Program,
    output: &mut TokenBuilder,
) -> Result<bool, RulesTextErrorKind> {
    if ability.programs.continuous.is_empty() {
        return Ok(false);
    }
    let (catalog, ability) = with_primary_resolution(catalog, ability, primary)?;
    let rendered = match ability.programs.continuous.len() {
        1 => render_pump(&catalog, face, &ability),
        2 => super::continuous_render::render_pump_and_grant_keyword(&catalog, face, &ability),
        _ => return Ok(false),
    }?;
    output.extend(rendered);
    Ok(true)
}

fn render_tap_group(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    primary: &Program,
    output: &mut TokenBuilder,
) -> Result<bool, RulesTextErrorKind> {
    let mut tap_program = primary.clone();
    tap_program
        .parameters
        .retain(|parameter| parameter.value_type != ValueType::Player);
    let decoder = ProgramDecoder::new(&tap_program)?;
    if decoder.set_legal_targets_tapped().is_err() && decoder.set_object_tapped().is_err() {
        return Ok(false);
    }
    output.extend(super::action_render::render_set_tapped_with_decoder(
        catalog, face, ability, &decoder,
    )?);
    Ok(true)
}

fn with_primary_resolution(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    primary: &Program,
) -> Result<(DefinitionCatalog, AbilityDefinition), RulesTextErrorKind> {
    let id = ability
        .programs
        .resolution
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered rider resolution",
        ))?;
    let index = usize::try_from(id.index()).map_err(|_| {
        RulesTextErrorKind::InvalidProgramShape("registered rider resolution index")
    })?;
    let mut catalog = catalog.clone();
    let target = catalog
        .programs
        .get_mut(index)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered rider resolution",
        ))?;
    *target = primary.clone();
    Ok((catalog, ability.clone()))
}

fn append_clue_reminder(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    output: &mut TokenBuilder,
) -> Result<(), RulesTextErrorKind> {
    let Some(clue_id) = ability.token_definitions.last() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "registered Clue token definition",
        ));
    };
    let clue = catalog
        .token(*clue_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered Clue token definition",
        ))?;
    if !is_clue(catalog, clue) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "registered Clue token definition",
        ));
    }
    super::investigate_render::append_reminder(output);
    Ok(())
}

fn render_tap_restriction(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
    output: &mut TokenBuilder,
) -> Result<bool, RulesTextErrorKind> {
    if decoder
        .unique_action(vizier_rules::ActionKind::RestrictObjectUntap)
        .is_err()
    {
        return Ok(false);
    }
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one tap/restrict target",
        ));
    };
    super::tap_next_untap_render::append(
        catalog,
        target,
        decoder,
        output,
        super::tap_next_untap_render::TapWording::Sentence,
    )?;
    Ok(true)
}
