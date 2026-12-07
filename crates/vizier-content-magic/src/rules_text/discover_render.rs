//! Reconstruct discover from its typed action and operand binding.
use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("discover action and limit");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if !ability.targets.is_empty() {
        return super::discover_composed_render::render(catalog, ability);
    }
    let limit = crate::discover_limit(program).ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    if let Some(trigger) = &ability.trigger {
        let mut unconditional = trigger.clone();
        if unconditional.intervening_condition
            == Some(crate::TriggerConditionDefinition::SourceWasCast)
        {
            unconditional.intervening_condition = None;
        }
        super::trigger_render::append_simple_trigger_prefix(
            &mut output,
            catalog,
            face,
            ability,
            &unconditional,
        )?;
        if trigger.intervening_condition == Some(crate::TriggerConditionDefinition::SourceWasCast) {
            output.text(", if you cast it");
        }
        output.text(", discover ");
    } else {
        if ability.kind == AbilityKind::Triggered {
            return Err(invalid());
        }
        if ability.kind == AbilityKind::Activated {
            output.extend(ability_activation_prefix(catalog, face, ability)?);
        }
        output.text("Discover ");
    }
    output.token(RulesTextToken::Number(NumberToken {
        expression: limit,
        style: NumberStyle::Digits,
    }));
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
