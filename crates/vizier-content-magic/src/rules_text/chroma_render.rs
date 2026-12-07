//! Reconstruct the chroma label and colored-symbol quantities from typed data.
use super::fragments::TokenBuilder;
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, CharacteristicCount, DefinitionCatalog, ManaColor,
    StaticOperation,
};

pub(super) fn color_name(color: ManaColor) -> &'static str {
    match color {
        ManaColor::White => "white",
        ManaColor::Blue => "blue",
        ManaColor::Black => "black",
        ManaColor::Red => "red",
        ManaColor::Green => "green",
        ManaColor::Colorless => "colorless",
    }
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut tokens = render_unlabelled(catalog, face, ability)?;
    tokens.insert(0, RulesTextToken::Text("Chroma — ".into()));
    Ok(tokens)
}

pub(super) fn render_unlabelled(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("colored mana symbol count");
    if ability.kind == crate::AbilityKind::Static {
        let contribution = ability.static_contributions.first();
        let id = contribution
            .map(|value| value.program)
            .or_else(|| ability.programs.continuous.first().copied())
            .ok_or_else(invalid)?;
        let program = catalog.program(id).ok_or_else(invalid)?;
        match crate::decode_static_operation(program).map_err(|_| invalid())? {
            StaticOperation::DefinePowerToughness { power, toughness } => {
                return Ok(
                    super::static_characteristic_render::render_characteristic_definition(
                        face,
                        ability,
                        power.as_ref(),
                        toughness.as_ref(),
                    ),
                );
            }
            StaticOperation::ModifyPowerToughnessByCount {
                subject_count: true,
                count: CharacteristicCount::OwnManaSymbols(color),
                power,
                toughness,
            } => {
                let contribution = contribution.ok_or_else(invalid)?;
                let mut output = TokenBuilder::default();
                output.extend(super::static_render::static_each_subject(
                    catalog,
                    &contribution.selector,
                )?);
                output.text(format!(
                    " gets {power:+}/{toughness:+} for each {} mana symbol in its mana cost.",
                    color_name(color)
                ));
                return Ok(output.finish());
            }
            _ => return Err(invalid()),
        }
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    if let Some((color, factor)) = crate::chroma_reveal::decode(program) {
        return Ok(vec![RulesTextToken::Text(format!(
            "Reveal any number of cards in your hand. You gain {factor} life for each {} mana symbol in those cards' mana costs.",
            color_name(color)
        ))]);
    }
    let crate::ResolutionNumberExpression::ControllerDevotion { color } =
        super::decode::ProgramDecoder::new(program)?.create_token_count()?
    else {
        return Err(invalid());
    };
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let [token] = ability.token_definitions.as_slice() else {
        return Err(invalid());
    };
    let token = catalog.token(*token).ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    if super::trigger_render::append_simple_trigger_prefix(
        &mut output,
        catalog,
        face,
        ability,
        trigger,
    )? != super::trigger_render::SimpleTriggerContext::SourceEnters
    {
        return Err(invalid());
    }
    output.text(", ");
    super::misc_render::append_token_creation(
        &mut output,
        catalog,
        face,
        super::misc_render::TokenQuantity::Fixed(1),
        token,
        true,
        false,
    )?;
    output.text(format!(
        " for each {} mana symbol in the mana costs of permanents you control.",
        color_name(color)
    ));
    Ok(output.finish())
}
