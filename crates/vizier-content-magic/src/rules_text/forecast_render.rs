//! Forecast's typed reveal cost supplies its keyword and reminder envelope.
use super::{
    ReminderPolicy, RulesTextBlock, RulesTextErrorKind, RulesTextRenderer, RulesTextToken,
};
use crate::{
    AbilityDefinition, AbilityZone, ActivationTiming, ActivationTracking, AdditionalCostDefinition,
};

pub(super) const fn reveal_cost(creature_word: bool) -> &'static str {
    if creature_word {
        "Reveal this creature from your hand"
    } else {
        "Reveal this card from your hand"
    }
}

pub(super) fn render(
    renderer: &RulesTextRenderer<'_>,
    ability: &AbilityDefinition,
) -> Option<Result<RulesTextBlock, RulesTextErrorKind>> {
    if !ability
        .additional_costs
        .iter()
        .any(|cost| matches!(cost, AdditionalCostDefinition::ForecastReveal { .. }))
    {
        return None;
    }
    Some(render_inner(renderer, ability))
}

fn render_inner(
    renderer: &RulesTextRenderer<'_>,
    ability: &AbilityDefinition,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("forecast activation");
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    if ability.active_zones.zones != [AbilityZone::Hand]
        || activation.timing != ActivationTiming::during_step(crate::TriggerStep::Upkeep, true)
        || activation.tracking != ActivationTracking::OnceEachTurn
    {
        return Err(invalid());
    }
    let mut ordinary = ability.clone();
    ordinary
        .additional_costs
        .retain(|cost| !matches!(cost, AdditionalCostDefinition::ForecastReveal { .. }));
    ordinary.active_zones.zones = vec![AbilityZone::Battlefield];
    let activation = ordinary.activation.as_mut().ok_or_else(invalid)?;
    activation.timing = ActivationTiming::Any;
    activation.tracking = ActivationTracking::None;
    let mut block = renderer.render_ability(&ordinary)?;
    let creature_word = ability
        .additional_costs
        .iter()
        .find_map(|cost| {
            if let AdditionalCostDefinition::ForecastReveal { creature_word } = cost {
                Some(*creature_word)
            } else {
                None
            }
        })
        .ok_or_else(invalid)?;
    let mut reveal = vec![RulesTextToken::Text(
        if creature_word {
            ", Reveal this creature"
        } else {
            ", Reveal this card"
        }
        .to_owned(),
    )];
    reveal.push(RulesTextToken::Text(" from your hand".to_owned()));
    let index = block
        .tokens
        .iter()
        .position(|token| matches!(token, RulesTextToken::Text(text) if text.starts_with(": ")))
        .ok_or_else(invalid)?;
    block.tokens.splice(index..index, reveal);
    block
        .tokens
        .insert(0, RulesTextToken::Text("Forecast — ".to_owned()));
    if renderer.reminder_policy() == ReminderPolicy::Standard {
        block.tokens.push(RulesTextToken::Text(
            " (Activate only during your upkeep and only once each turn.)".to_owned(),
        ));
    }
    Ok(block)
}
