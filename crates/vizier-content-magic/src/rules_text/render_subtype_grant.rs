use crate::{
    AbilityDefinition, DefinitionCatalog, NumberExpr, PermanentType, StaticControllerScope,
    StaticObjectRelation, StaticSelectorDefinition,
};

use super::super::fragments::{TokenBuilder, append_power_toughness_modifier};
use super::super::{
    NumberStyle, NumberToken, ReminderPolicy, RulesTextErrorKind, RulesTextToken,
    SemanticTokenKind, TermCase,
};
use super::RulesTextRenderer;

pub(super) fn render_frenzy_grant(
    renderer: &RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    granted: &AbilityDefinition,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if super::super::artifact_animation_render::mechanic_name(catalog, granted)
        != Some("modify.source_power_toughness_turn_unblocked")
    {
        return Ok(None);
    }

    let [subtype] = selector.subtypes.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one granted frenzy subtype",
        ));
    };
    let creature = catalog
        .registries
        .card_types
        .id_for(PermanentType::Creature.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            SemanticTokenKind::CardType,
        ))?;
    let creatures_only = match selector.permanent_types.as_slice() {
        [selector_creature] if *selector_creature == creature => true,
        [] => false,
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "granted frenzy permanent types",
            ));
        }
    };
    if !selector.excluded_permanent_types.is_empty()
        || selector.supertype.is_some()
        || selector.color.is_some()
        || selector.color_negated
        || selector.controller != StaticControllerScope::Any
        || selector.tapped.is_some()
        || selector.source_tapped.is_some()
        || selector.attacking
        || selector.blocking
        || selector.object_relation != StaticObjectRelation::Any
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "granted frenzy selector axes",
        ));
    }

    let (power, toughness) =
        super::super::source_combat_pump_render::unblocked_until_end_of_turn_modifier(
            catalog, granted,
        )?;
    let NumberExpr::Constant(amount) = power else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "constant granted frenzy amount",
        ));
    };
    if amount <= 0 || toughness != NumberExpr::Constant(0) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "positive power-only granted frenzy pump",
        ));
    }

    let mut output = TokenBuilder::default();
    output.text("All ");
    output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
    output.text(if creatures_only {
        " creatures have frenzy "
    } else {
        "s have frenzy "
    });
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(amount),
        style: NumberStyle::Digits,
    }));
    output.text(".");
    if renderer.reminder_policy() == ReminderPolicy::Standard {
        output.text(" (Whenever a ");
        output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
        output.text(" attacks and isn't blocked, it gets ");
        append_power_toughness_modifier(&mut output, power, toughness);
        output.text(" until end of turn.)");
    }
    Ok(Some(output.finish()))
}
