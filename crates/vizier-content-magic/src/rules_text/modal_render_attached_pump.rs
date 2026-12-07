use vizier_rules::DurationKind;

use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, DefinitionCatalog, StaticOperation,
    decode_static_operation,
};

use super::super::decode::ProgramDecoder;
use super::super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, append_power_toughness_modifier,
    effect_recipient,
};
use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(in crate::rules_text) fn render_attached_pump_choice(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if !ability.traits.contains(&AbilityTrait::UsesAttachedObject) {
        return Err(invalid());
    }
    if ability.mode_choice.is_some() || !ability.targets.is_empty() {
        return Err(invalid());
    }
    let [continuous_id] = ability.programs.continuous.as_slice() else {
        return Err(invalid());
    };
    let continuous = catalog.program(*continuous_id).ok_or_else(invalid)?;
    let StaticOperation::ModifyCapturedPowerToughness {
        target_capture: 0,
        power_capture: 1,
        toughness_capture: 2,
    } = decode_static_operation(continuous).map_err(|_| invalid())?
    else {
        return Err(invalid());
    };
    let resolution = ability.programs.resolution.ok_or_else(invalid)?;
    let program = catalog.program(resolution).ok_or_else(invalid)?;
    let [
        vizier_rules::Operation::Select { .. },
        vizier_rules::Operation::Choose { .. },
        vizier_rules::Operation::If {
            then_operations,
            else_operations,
            ..
        },
        vizier_rules::Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let mut modifiers = Vec::new();
    for branch in [then_operations, else_operations] {
        let mut branch_program = program.clone();
        branch_program.operations.clone_from(branch);
        branch_program
            .operations
            .push(vizier_rules::Operation::Return);
        let decoder = ProgramDecoder::new(&branch_program)?;
        decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
        decoder.require_continuous_target_capture(ability, 0)?;
        modifiers.push((decoder.captured_number(1)?, decoder.captured_number(2)?));
    }
    let [ability_register, player] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    if ability_register.value_type != vizier_rules::ValueType::Ability
        || player.value_type != vizier_rules::ValueType::Player
    {
        return Err(invalid());
    }
    let mut expected = vizier_content_text::binary_choice::operations(
        *player,
        2,
        0,
        [then_operations.clone(), else_operations.clone()],
    );
    expected.push(vizier_rules::Operation::Return);
    if expected != program.operations {
        return Err(invalid());
    }
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.extend(effect_recipient(catalog, face, ability, true)?);
    output.text(" gets ");
    append_power_toughness_modifier(&mut output, modifiers[0].0.clone(), modifiers[0].1.clone());
    output.text(" or ");
    append_power_toughness_modifier(&mut output, modifiers[1].0.clone(), modifiers[1].1.clone());
    output.text(" until end of turn.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("attached pump mode choice")
}
