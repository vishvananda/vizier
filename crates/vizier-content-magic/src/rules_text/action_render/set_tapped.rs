use super::{
    AbilityDefinition, AbilitySource, AbilityTrait, DefinitionCatalog, ProgramDecoder,
    RulesTextErrorKind, RulesTextToken, TokenBuilder, ability_activation_prefix, activation_suffix,
    effect_recipient, resolution_program,
};

pub(in crate::rules_text) fn render_set_tapped(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    render_set_tapped_with_decoder(catalog, face, ability, &decoder)
}

pub(in crate::rules_text) fn render_set_tapped_with_decoder(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let chosen_x_targets = ability.traits.contains(&AbilityTrait::TargetsEqualChosenX);
    let group = decoder.selects_legal_targets();
    let tapped = if decoder.has_attached_object_tap_action() {
        decoder.attached_object_tapped()?
    } else if group
        || super::super::target_group_tap::set_tapped_requires_legal_target_group(
            chosen_x_targets,
            ability.targets.first().map(|target| target.maximum),
        )
    {
        decoder.set_legal_targets_tapped()?
    } else {
        decoder.set_object_tapped()?
    };
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text(if tapped { "Tap " } else { "Untap " });
    if group {
        let [target] = ability.targets.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one tap target group",
            ));
        };
        output.extend(super::super::ordered_object_effects_render::group_phrase(
            catalog,
            target,
            chosen_x_targets,
        )?);
    } else {
        output.extend(effect_recipient(catalog, face, ability, false)?);
    }
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
