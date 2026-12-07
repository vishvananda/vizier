//! Decode endure's complete executable graph and Spirit definition.
use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, NumberExpr};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("endure counters or Spirit");
    if !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let [token] = ability.token_definitions.as_slice() else {
        return Err(invalid());
    };
    let token = catalog.token(*token).ok_or_else(invalid)?;
    let Some(NumberExpr::Constant(amount)) = token.power else {
        return Err(invalid());
    };
    let amount = u16::try_from(amount).map_err(|_| invalid())?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    let spirit = catalog
        .registries
        .subtypes
        .id_for("Spirit")
        .ok_or_else(invalid)?;
    if token.toughness != token.power
        || token.colors.bits() != 1
        || token.type_line.card_types != [creature]
        || token.type_line.subtypes != [spirit]
        || !token.type_line.supertypes.is_empty()
        || !token.abilities.is_empty()
        || !token.keywords.is_empty()
        || token.transform_into.is_some()
        || catalog
            .registries
            .card_names
            .get(token.name)
            .is_none_or(|name| name.external_id != "Spirit Token")
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if !crate::endure_program::matches(program, amount) {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    match ability.kind {
        AbilityKind::Triggered => {
            if !ability
                .trigger
                .as_deref()
                .is_some_and(crate::card_shape::is_source_entry_trigger)
            {
                return Err(invalid());
            }
            super::trigger_render::append_simple_trigger_prefix(
                &mut output,
                catalog,
                face,
                ability,
                ability.trigger.as_ref().ok_or_else(invalid)?,
            )?;
            output.text(", it endures ");
        }
        AbilityKind::Activated => {
            output.extend(ability_activation_prefix(catalog, face, ability)?);
            output.extend(super::fragments::source_subject(
                catalog, face, ability, true,
            ));
            output.text(" endures ");
        }
        AbilityKind::Spell | AbilityKind::Static => return Err(invalid()),
    }
    number(&mut output, amount, NumberStyle::Digits);
    output.text(".");
    let mechanic = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .ok_or_else(invalid)?;
    if mechanic.external_id.ends_with(".reminder") {
        output.text(" (Put ");
        if amount == 1 {
            output.text("a");
        } else {
            number(&mut output, amount, NumberStyle::Word);
        }
        output.text(if amount == 1 {
            " +1/+1 counter on it or create a "
        } else {
            " +1/+1 counters on it or create a "
        });
        number(&mut output, amount, NumberStyle::Digits);
        output.text("/");
        number(&mut output, amount, NumberStyle::Digits);
        output.text(" white Spirit creature token.)");
    }
    if ability.kind == AbilityKind::Activated {
        output.extend(activation_suffix(
            catalog,
            face,
            ability.activation.as_ref().ok_or_else(invalid)?,
        ));
    }
    Ok(output.finish())
}

fn number(output: &mut TokenBuilder, amount: u16, style: NumberStyle) {
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(i64::from(amount)),
        style,
    }));
}
