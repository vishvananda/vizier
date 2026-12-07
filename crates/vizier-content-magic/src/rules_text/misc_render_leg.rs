use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, StaticOperation, decode_static_operation,
};
use vizier_rules::{ActionKind, Operation, ResourceSequenceKind, SelectorKind, ValueType};

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix, target_phrase};
use super::misc_render::resolution_program;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render_target_color_choice(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    decoder.target_color_choice()?;
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one target color-changing target group",
        ));
    };
    let [continuous_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one target color-changing contribution",
        ));
    };
    let continuous =
        catalog
            .program(*continuous_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered target color contribution",
            ))?;
    if !matches!(
        decode_static_operation(continuous),
        Ok(StaticOperation::SetSourceChosenColor {
            target_capture: 0,
            color_capture: 1,
        })
    ) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target chosen-color contribution",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" becomes the color of your choice.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_each_player_may_put_permanent_from_hand(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    let decoder = ProgramDecoder::new(program)?;
    let [players, mode, parameter, controller] =
        decoder.action(ActionKind::EachPlayerResourceSequence)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "each-player hand permanent action",
        ));
    };
    if controller.value_type != ValueType::Player
        || ResourceSequenceKind::from_operands(
            decoder.integer(*mode)?,
            decoder.integer(*parameter)?,
        ) != Some(ResourceSequenceKind::EachPlayerMayPutPermanentFromHand)
        || !program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::Select {
                    out,
                    selector: SelectorKind::PlayersInTurnOrder,
                    inputs,
                    ..
                } if *out == *players && inputs.is_empty()
            )
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "each-player hand permanent operands",
        ));
    }
    Ok(vec![RulesTextToken::Text(
        "Starting with you, each player may put a permanent card from their hand onto the battlefield. Repeat this process until no one puts a card onto the battlefield.".to_owned(),
    )])
}

pub(super) fn render_target_colors_choice(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one target for nonempty color-set choice",
        ));
    };
    if *resolution_program(catalog, ability)? != crate::chosen_colors::resolution()
        || ability.programs.continuous.len() != 1
        || catalog.program(ability.programs.continuous[0])
            != Some(&crate::chosen_colors::contribution())
        || ability.activation.is_some()
        || ability
            .traits
            .contains(&crate::AbilityTrait::UsesAttachedObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "target nonempty color-set choice",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" becomes the color or colors of your choice.");
    Ok(output.finish())
}

pub(super) fn render_attached_colors_choice(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if *resolution_program(catalog, ability)? != crate::chosen_colors::resolution()
        || ability.programs.continuous.len() != 1
        || catalog.program(ability.programs.continuous[0])
            != Some(&crate::chosen_colors::contribution())
        || !ability.targets.is_empty()
        || !ability
            .traits
            .contains(&crate::AbilityTrait::UsesAttachedObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached nonempty color-set choice",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Enchanted creature becomes the color or colors of your choice.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
