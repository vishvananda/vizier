//! Temporary base stats use the same typed source and target captures.
use super::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, DurationKind, NumberStyle, NumberToken,
    ProgramDecoder, RulesTextErrorKind, RulesTextToken, StaticOperation, TokenBuilder, ValueType,
    ability_activation_prefix, activation_suffix, decode_static_operation, effect_recipient,
    resolution_program,
};

pub(crate) fn render_set_base_power_toughness(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [continuous_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one base power/toughness contribution",
        ));
    };
    let continuous =
        catalog
            .program(*continuous_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered base power/toughness contribution",
            ))?;
    let StaticOperation::SetCapturedBasePowerToughness {
        target_capture,
        power_capture,
        toughness_capture,
    } = decode_static_operation(continuous).map_err(|_| {
        RulesTextErrorKind::InvalidProgramShape("typed base power/toughness contribution")
    })?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured base power and toughness contribution",
        ));
    };
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    decoder.require_capture(
        target_capture,
        if ability.targets.is_empty() {
            ValueType::Object
        } else {
            ValueType::Target
        },
    )?;
    let power = decoder.captured_number(power_capture)?;
    let toughness = toughness_capture
        .map(|capture| decoder.captured_number(capture))
        .transpose()?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.extend(effect_recipient(catalog, face, ability, true)?);
    output.text(if toughness.is_some() {
        " has base power and toughness "
    } else {
        " has base power "
    });
    output.token(RulesTextToken::Number(NumberToken {
        expression: power,
        style: NumberStyle::Digits,
    }));
    if let Some(toughness) = toughness {
        output.text("/");
        output.token(RulesTextToken::Number(NumberToken {
            expression: toughness,
            style: NumberStyle::Digits,
        }));
    }
    output.text(" until end of turn.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
