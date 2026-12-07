//! Reconstruct fading only from the complete typed entry/upkeep contract.
use super::token::{RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefId, AbilityKind, AbilityZone, CounterKind, DefinitionCatalog, StaticOperation,
};

pub(super) fn render_group(
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let mechanic = |id| {
        catalog
            .ability(id)
            .and_then(|a| super::artifact_animation_render::mechanic_name(catalog, a))
    };
    if !ids
        .iter()
        .any(|id| mechanic(*id) == Some("keyword.fading.entry"))
    {
        return Ok(None);
    }
    let invalid = || RulesTextErrorKind::InvalidProgramShape("fading entry/upkeep contract");
    let mut tokens = Vec::new();
    let (pairs, remainder) = ids.as_chunks::<2>();
    for pair in pairs {
        let entry = catalog.ability(pair[0]).ok_or_else(invalid)?;
        let upkeep = catalog.ability(pair[1]).ok_or_else(invalid)?;
        if entry.owner != upkeep.owner
            || entry.kind != AbilityKind::Static
            || upkeep.kind != AbilityKind::Triggered
            || mechanic(pair[0]) != Some("keyword.fading.entry")
            || mechanic(pair[1]) != Some("keyword.fading.upkeep")
            || entry.active_zones.zones != [AbilityZone::Battlefield]
            || upkeep.active_zones.zones != [AbilityZone::Battlefield]
            || entry.activation.is_some()
            || entry.trigger.is_some()
            || !entry.targets.is_empty()
            || upkeep.activation.is_some()
            || !upkeep.targets.is_empty()
            || upkeep.traits
                != std::collections::BTreeSet::from([crate::AbilityTrait::TriggeredAbility])
            || upkeep.resolution_payment.is_some()
            || upkeep.resolution_sacrifice.is_some()
            || upkeep.resolution_object_choice.is_some()
            || upkeep.mode_choice.is_some()
        {
            return Err(invalid());
        }
        let StaticOperation::EntersWithCounters {
            counter: CounterKind::Fade,
            count,
        } = crate::decode_static_operation(
            catalog
                .program(entry.programs.replacement.ok_or_else(invalid)?)
                .ok_or_else(invalid)?,
        )
        .map_err(|_| invalid())?
        else {
            return Err(invalid());
        };
        let trigger = upkeep.trigger.as_ref().ok_or_else(invalid)?;
        if **trigger
            != (crate::TriggerDefinition {
                event: crate::TriggerEventKind::StepOrPhase,
                additional_events: Vec::new(),
                step: Some(crate::TriggerStep::Upkeep),
                source_tap_condition: crate::SourceTapCondition::Any,
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                condition_program: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: crate::TriggerControllerScope::SourceController,
                exclude_source: false,
                subject: crate::TriggerSubject::Any,
                captures: Vec::new(),
                observation_condition: None,
            })
            || catalog.program(upkeep.programs.resolution.ok_or_else(invalid)?)
                != Some(&crate::source_counter_fallback::program(CounterKind::Fade))
        {
            return Err(invalid());
        }
        let word = if tokens.is_empty() {
            "Fading"
        } else {
            "fading"
        };
        if !tokens.is_empty() {
            tokens.push(RulesTextToken::Text(", ".to_owned()));
        }
        tokens.push(RulesTextToken::Text(format!("{word} {count}")));
    }
    if !remainder.is_empty() {
        return Err(invalid());
    }
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens,
    }))
}
