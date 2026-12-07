use vizier_rules::{ActionKind, ProposalKind};

use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, DefinitionCatalog, ResolutionPaymentCost,
    TriggerConditionDefinition, TriggerEventKind,
};

use super::{decoder, number_expr, trigger};
use crate::rules_text::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, mana_cost_tokens, object_subject,
};
use crate::rules_text::token::{RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render_land_mana(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let decoder = decoder(catalog, ability)?;
    let mana = decoder.add_resource()?;
    let chosen_color = attached_land_adds_source_chosen_color(&decoder);
    let kind = mana.kind;
    if trigger.event != TriggerEventKind::AbilityActivated
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || mana.amount != 1
        || (kind.is_none() && !chosen_color)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached land tapped for additional mana",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever enchanted land is tapped for mana, its controller adds an additional ");
    if let Some(kind) = kind {
        output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(kind)));
    } else {
        output.text("one mana of the chosen color");
    }
    output.text(".");
    Ok(output.finish())
}

fn attached_land_adds_source_chosen_color(decoder: &super::ProgramDecoder<'_>) -> bool {
    let [source, player] = decoder.program.parameters.as_slice() else {
        return false;
    };
    if player.value_type != vizier_rules::ValueType::Player
        || source.value_type != vizier_rules::ValueType::Object
    {
        return false;
    }
    let Ok([action_player, color, amount]) =
        decoder.unique_action(vizier_rules::ActionKind::AddResource)
    else {
        return false;
    };
    *action_player == *player
        && decoder.integer(*amount).ok() == Some(1)
        && decoder.program.operations.iter().any(|operation| {
            matches!(
                operation,
                vizier_rules::Operation::Query {
                    out,
                    kind: vizier_rules::QueryKind::ObjectChosenColor,
                    inputs,
                } if out == color && inputs.as_slice() == [*source]
            )
        })
}

pub(super) fn render_keyword_removal(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let Some(TriggerConditionDefinition::AttachedObjectHasKeyword { keyword }) =
        trigger.intervening_condition
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-object keyword condition",
        ));
    };
    let decoder = decoder(catalog, ability)?;
    let [_, amount] = decoder.unique_proposal(ProposalKind::Damage)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-object damage",
        ));
    };
    decoder.require_action(ActionKind::CreateContinuousEffect)?;
    let mut output = TokenBuilder::default();
    output.text("When this Aura enters, if enchanted creature has ");
    output.token(RulesTextToken::Keyword(keyword, TermCase::Lowercase));
    output.text(", ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals ");
    output.token(number_expr(decoder.number(*amount)?));
    output.text(" damage to that creature and ");
    output.extend(object_subject(catalog, face, false));
    output.text(" gains \"Enchanted creature loses ");
    output.token(RulesTextToken::Keyword(keyword, TermCase::Lowercase));
    output.text(".\"");
    Ok(output.finish())
}

pub(super) fn render_payment_life(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let _trigger = trigger(ability)?;
    if ability.resolution_object_choice.is_some() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-controller payment without an object choice",
        ));
    }
    let payment =
        ability
            .resolution_payment
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "attached-controller payment",
            ))?;
    let ResolutionPaymentCost::Fixed(cost) = payment.cost else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "fixed attached-controller payment",
        ));
    };
    let decoder = decoder(catalog, ability)?;
    let [_, amount] = decoder.unique_proposal(ProposalKind::LifeChange)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached payment life gain",
        ));
    };
    let mut output = TokenBuilder::default();
    output.text("Enchanted land has \"At the beginning of your upkeep, you may pay ");
    output.extend(mana_cost_tokens(catalog, cost)?);
    output.text(". If you do, you gain ");
    output.token(number_expr(decoder.number(*amount)?));
    output.text(" life.\"");
    Ok(output.finish())
}

pub(super) fn render_untap(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if decoder(catalog, ability)?.set_object_tapped()?
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-object untap activation",
        ));
    }
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached untap activation",
        ))?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Untap enchanted creature.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}
