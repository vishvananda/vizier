//! Impending renders from its elected cost, its number and the end step
//! trigger of the group (CR 702.176a).
#![forbid(clippy::wildcard_enum_match_arm)]

use super::fragments::mana_cost_tokens;
use super::token::{RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefId, AbilityKind, AbilityZone, DefinitionCatalog, TriggerConditionDefinition,
    TriggerEventKind, TriggerStep,
};
use vizier_rules::Operation;

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("impending cost and end step trigger")
}

pub(super) fn render_group(
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let abilities = ids
        .iter()
        .map(|id| catalog.ability(*id).ok_or_else(invalid))
        .collect::<Result<Vec<_>, _>>()?;
    let named = |ability: &crate::AbilityDefinition, name: &str| {
        catalog
            .registries
            .mechanics
            .get(ability.mechanic)
            .is_some_and(|entry| entry.external_id == name)
    };
    if !abilities
        .iter()
        .any(|ability| named(ability, "casting.impending"))
    {
        return Ok(None);
    }
    let [election, removal] = abilities.as_slice() else {
        return Err(invalid());
    };
    let trigger = removal.trigger.as_ref().ok_or_else(invalid)?;
    if election.kind != AbilityKind::Activated
        || election.active_zones.zones != [AbilityZone::Hand]
        || !election.targets.is_empty()
        || !election.additional_costs.is_empty()
        || !named(removal, "casting.impending")
        || removal.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::End)
        || trigger.intervening_condition != Some(TriggerConditionDefinition::SourceImpending)
    {
        return Err(invalid());
    }
    let program = election
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [Operation::ConstInt { value, .. }, Operation::Return] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let cost = election
        .activation
        .as_ref()
        .and_then(|activation| activation.mana_cost)
        .ok_or_else(invalid)?;
    let mut tokens = vec![RulesTextToken::Text(format!("Impending {value}—"))];
    tokens.extend(mana_cost_tokens(catalog, cost)?);
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens,
    }))
}
