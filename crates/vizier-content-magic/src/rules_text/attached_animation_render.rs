//! Decode an animation composed from independently typed characteristic axes.
use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, ability_activation_prefix, attached_subject};
use super::{AbilitySource, RulesTextErrorKind, RulesTextRenderer, RulesTextToken};
use crate::{
    AbilityDefinition, CardTypeChangeMode, DefinitionCatalog, StaticOperation,
    decode_static_operation,
};
use vizier_rules::{DurationKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached land animation axes");
    if !ability.targets.is_empty()
        || !ability
            .traits
            .contains(&crate::AbilityTrait::UsesAttachedObject)
    {
        return Err(invalid());
    }
    let resolution = super::misc_render::resolution_program(catalog, ability)?;
    let decoder = ProgramDecoder::new(resolution)?;
    decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    decoder.require_capture(0, ValueType::Target)?;
    let mut types = None;
    let mut color = None;
    let mut power = None;
    let mut granted = None;
    for id in &ability.programs.continuous {
        let program = catalog.program(*id).ok_or_else(invalid)?;
        match decode_static_operation(program).map_err(|_| invalid())? {
            StaticOperation::ChangeCapturedCardTypes {
                target_capture: 0,
                card_types,
                subtype,
                type_change: CardTypeChangeMode::RetainExisting,
            } if types.is_none() => {
                if card_types.iter().flatten().count() != 1
                    || !card_types.contains(&Some(crate::PermanentType::Creature))
                {
                    return Err(invalid());
                }
                types = subtype;
            }
            StaticOperation::SetCapturedColor {
                target_capture: 0,
                color_capture,
            } if color.is_none() => {
                let crate::NumberExpr::Constant(value) = decoder.captured_number(color_capture)?
                else {
                    return Err(invalid());
                };
                color = u8::try_from(value).ok();
            }
            StaticOperation::SetCapturedBasePowerToughness {
                target_capture: 0,
                power_capture,
                toughness_capture: Some(toughness_capture),
            } if power.is_none() => {
                power = Some((
                    decoder.captured_number(power_capture)?,
                    decoder.captured_number(toughness_capture)?,
                ));
            }
            StaticOperation::GrantAbility {
                ordinal,
                independent: true,
                only_if_no_rampage: false,
            } if granted.is_none() => granted = Some(ordinal),
            _ => return Err(invalid()),
        }
    }
    let (power, toughness) = power.ok_or_else(invalid)?;
    let subtype = types.ok_or_else(invalid)?;
    let subtype = catalog
        .registries
        .subtypes
        .id_for(subtype)
        .ok_or_else(invalid)?;
    let color = crate::ManaColor::ALL
        .into_iter()
        .find(|candidate| Some(*candidate as u8) == color)
        .ok_or_else(invalid)?;
    let granted = granted
        .and_then(|ordinal| {
            catalog
                .abilities
                .iter()
                .find(|candidate| candidate.owner == ability.owner && candidate.ordinal == ordinal)
        })
        .ok_or_else(invalid)?;
    let mut rendered =
        RulesTextRenderer::for_embedded_token(catalog, face)?.render_ability(granted)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Until end of turn, ");
    output.extend(attached_subject(catalog, face, false)?);
    output.text(" becomes a ");
    output.token(RulesTextToken::Number(super::token::NumberToken {
        expression: power,
        style: super::token::NumberStyle::Digits,
    }));
    output.text("/");
    output.token(RulesTextToken::Number(super::token::NumberToken {
        expression: toughness,
        style: super::token::NumberStyle::Digits,
    }));
    output.text(" ");
    output.text(super::color_name(color));
    output.text(" ");
    output.token(RulesTextToken::Subtype(
        subtype,
        super::token::TermCase::Canonical,
    ));
    output.text(" creature with \"");
    let source_type =
        super::fragments::object_subject_card_type(catalog, face).ok_or_else(invalid)?;
    super::render::resolution::granted_source::replace_source_subject(
        &mut rendered.tokens,
        source_type,
        catalog.registries.card_types.id_for("Creature"),
        catalog.registries.subtypes.id_for("Aura"),
    );
    output.extend(rendered.tokens);
    output.text("\" It's still a land.");
    Ok(output.finish())
}
