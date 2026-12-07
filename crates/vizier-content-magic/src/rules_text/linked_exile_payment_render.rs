use crate::{
    AbilityDefId, AbilityDefinition, DefinitionCatalog, ResolutionPaymentCost,
    ResolutionPaymentOutcome, TriggerPlayer,
};

use super::fragments::mana_cost_tokens;
use super::{RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken};

const LINKED_EXILE: &str = "zone.exile_target_until_source_leaves";
const ANY_PLAYER_PAYMENT: &str = "trigger.resolution_any_player_payment";

pub(super) fn composite_group(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    candidates: &[AbilityDefId],
) -> Option<Vec<AbilityDefId>> {
    if mechanic_name(catalog, ability) != Some(LINKED_EXILE) {
        return None;
    }
    let upkeep = candidates.iter().copied().find(|candidate| {
        catalog.ability(*candidate).is_some_and(|definition| {
            definition.owner == ability.owner
                && mechanic_name(catalog, definition) == Some(ANY_PLAYER_PAYMENT)
        })
    })?;
    Some(vec![ability.id, upkeep])
}

pub(super) fn render_group(
    catalog: &DefinitionCatalog,
    ability_ids: &[AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let [entry_id, upkeep_id] = ability_ids else {
        return Ok(None);
    };
    let entry = catalog
        .ability(*entry_id)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    let upkeep = catalog
        .ability(*upkeep_id)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    if mechanic_name(catalog, entry) != Some(LINKED_EXILE)
        || mechanic_name(catalog, upkeep) != Some(ANY_PLAYER_PAYMENT)
    {
        return Ok(None);
    }
    let Some(payment) = &upkeep.resolution_payment else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "linked-exile payment",
        ));
    };
    let ResolutionPaymentCost::Fixed(cost) = payment.cost else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "linked-exile fixed payment",
        ));
    };
    if payment.payer != TriggerPlayer::AnyPlayer
        || payment.effect_on != ResolutionPaymentOutcome::Declined
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "linked-exile any-player payment",
        ));
    }
    let mut tokens = vec![RulesTextToken::Text(
        "When this enchantment enters, exile target creature.\nAt the beginning of your upkeep, sacrifice this enchantment unless any player pays "
            .to_owned(),
    )];
    tokens.extend(mana_cost_tokens(catalog, cost)?);
    tokens.push(RulesTextToken::Text(
        ".\nWhen this enchantment leaves the battlefield, return the exiled card to the battlefield under its owner's control."
            .to_owned(),
    ));
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ability_ids.to_vec()),
        tokens,
    }))
}

fn mechanic_name<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<&'a str> {
    catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .map(|entry| entry.external_id.as_str())
}
