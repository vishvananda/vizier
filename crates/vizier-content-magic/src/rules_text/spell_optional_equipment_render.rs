use super::super::fragments::{
    TokenBuilder, append_power_toughness_modifier, effect_recipient, indefinite_article_for_text,
};
use super::super::token::{RulesTextBlockSource, RulesTextToken, TermCase};
use super::{RulesTextBlock, RulesTextRenderer};
use crate::{AbilityDefinition, AbilityKind, NumberExpr, RulesTextErrorKind};

pub(super) fn render(
    renderer: &RulesTextRenderer<'_>,
    ability: &AbilityDefinition,
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Spell {
        return Ok(None);
    }
    let Some(shape) = ability
        .programs
        .resolution
        .and_then(|id| renderer.catalog.program(id))
        .and_then(crate::optional_equipment_attachment::decode)
    else {
        return Ok(None);
    };
    let face = renderer
        .ability_source(ability.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    let subtype = renderer
        .catalog
        .registries
        .subtypes
        .id_for(shape.subtype)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attachment host subtype",
        ))?;
    let mut output = TokenBuilder::default();
    if shape.untap {
        output.text("Untap ");
    }
    output.extend(effect_recipient(
        renderer.catalog,
        face,
        ability,
        !shape.untap,
    )?);
    output.text(if shape.untap { ". It gets " } else { " gets " });
    append_power_toughness_modifier(
        &mut output,
        NumberExpr::Constant(shape.power),
        NumberExpr::Constant(shape.toughness),
    );
    output.text(" until end of turn. If it's ");
    output.text(indefinite_article_for_text(shape.subtype));
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text(", you may attach an Equipment you control to it.");
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::Ability(ability.id),
        tokens: output.finish(),
    }))
}
