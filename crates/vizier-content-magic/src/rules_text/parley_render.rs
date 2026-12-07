//! Decode the captured reveal, counted reward and final player draws.
use super::{
    RulesTextErrorKind, RulesTextToken,
    fragments::{TokenBuilder, ability_activation_prefix, activation_suffix},
};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, ManaColor, ManaKind,
    ManaSymbol,
};
use vizier_rules::Operation;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("counted top reveal");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let prefix = crate::counted_reveal::prefix();
    let suffix = crate::counted_reveal::suffix();
    if !program.operations.starts_with(&prefix)
        || !program.operations.ends_with(&suffix)
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let body = &program.operations[prefix.len()..program.operations.len() - suffix.len()];
    let mut output = TokenBuilder::default();
    if super::artifact_animation_render::mechanic_name(catalog, ability) == Some("parley") {
        output.text("Parley — ");
    }
    match ability.kind {
        AbilityKind::Activated => {
            if ability
                .activation
                .as_ref()
                .is_none_or(|a| a.is_mana_ability)
            {
                return Err(invalid());
            }
            output.extend(ability_activation_prefix(catalog, face, ability)?);
        }
        AbilityKind::Triggered => {
            let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
            super::trigger_render::append_simple_trigger_prefix(
                &mut output,
                catalog,
                face,
                ability,
                trigger,
            )?;
            output.text(", ");
        }
        AbilityKind::Spell => {}
        AbilityKind::Static => return Err(invalid()),
    }
    output.text(if ability.kind == AbilityKind::Triggered {
        "each"
    } else {
        "Each"
    });
    output.text(
        " player reveals the top card of their library. For each nonland card revealed this way, ",
    );
    if body == crate::counted_reveal::token_reward() {
        if program.parameters
            != [
                crate::counted_reveal::DEFINITION,
                crate::counted_reveal::CONTROLLER,
            ]
        {
            return Err(invalid());
        }
        let [token] = ability.token_definitions.as_slice() else {
            return Err(invalid());
        };
        let token = catalog.token(*token).ok_or_else(invalid)?;
        output.text("you ");
        super::misc_render::append_token_creation(
            &mut output,
            catalog,
            face,
            super::misc_render::TokenQuantity::Fixed(1),
            token,
            true,
            false,
        )?;
        output.text(".");
    } else {
        let [
            Operation::ConstInt { value: color, .. },
            _,
            Operation::ConstInt { value: life, .. },
            ..,
        ] = body
        else {
            return Err(invalid());
        };
        let color = [
            ManaColor::White,
            ManaColor::Blue,
            ManaColor::Black,
            ManaColor::Red,
            ManaColor::Green,
            ManaColor::Colorless,
        ]
        .into_iter()
        .find(|c| i64::from(*c as u8) == *color)
        .ok_or_else(invalid)?;
        let life = u16::try_from(*life).map_err(|_| invalid())?;
        if body != crate::counted_reveal::mana_life_reward(color, life)
            || program.parameters != [crate::counted_reveal::CONTROLLER]
        {
            return Err(invalid());
        }
        let kind = match color {
            ManaColor::White => ManaKind::White,
            ManaColor::Blue => ManaKind::Blue,
            ManaColor::Black => ManaKind::Black,
            ManaColor::Red => ManaKind::Red,
            ManaColor::Green => ManaKind::Green,
            ManaColor::Colorless => ManaKind::Colorless,
        };
        output.text("add ");
        output.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(kind)));
        output.text(format!(" and you gain {life} life."));
    }
    output.text(" Then each player draws a card.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
