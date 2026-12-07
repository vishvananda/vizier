//! Decode the whole Ravenous contract before reconstructing the keyword.
use super::decode::ProgramDecoder;
use super::token::{RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefId, AbilityKind, AbilityZone, CounterKind, DefinitionCatalog, NumberExpr,
    StaticOperation, TriggerConditionDefinition, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{ProposalKind, ValueType};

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
        .any(|id| mechanic(*id) == Some("keyword.ravenous.entry"))
    {
        return Ok(None);
    }
    let invalid = || RulesTextErrorKind::InvalidProgramShape("ravenous entry/draw contract");
    let [entry_id, draw_id] = ids else {
        return Err(invalid());
    };
    let entry = catalog.ability(*entry_id).ok_or_else(invalid)?;
    let draw = catalog.ability(*draw_id).ok_or_else(invalid)?;
    if mechanic(*entry_id) != Some("keyword.ravenous.entry")
        || mechanic(*draw_id) != Some("keyword.ravenous.draw")
        || entry.owner != draw.owner
        || entry.kind != AbilityKind::Static
        || draw.kind != AbilityKind::Triggered
        || entry.active_zones.zones != [AbilityZone::Battlefield]
        || draw.active_zones.zones != [AbilityZone::Battlefield]
        || entry.trigger.is_some()
        || entry.activation.is_some()
        || draw.activation.is_some()
        || !entry.targets.is_empty()
        || !draw.targets.is_empty()
        || draw.resolution_payment.is_some()
        || draw.resolution_sacrifice.is_some()
        || draw.resolution_object_choice.is_some()
        || draw.mode_choice.is_some()
        || draw.traits != std::collections::BTreeSet::from([crate::AbilityTrait::TriggeredAbility])
    {
        return Err(invalid());
    }
    let entry_program = catalog
        .program(entry.programs.replacement.ok_or_else(invalid)?)
        .ok_or_else(invalid)?;
    if crate::decode_static_operation(entry_program).map_err(|_| invalid())?
        != (StaticOperation::EntersWithVariableCounters {
            counter: CounterKind::PlusOnePlusOne,
        })
    {
        return Err(invalid());
    }
    let trigger = draw.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.from_zone.is_some()
        || trigger.intervening_condition
            != Some(TriggerConditionDefinition::SourceChosenXAtLeast { minimum: 5 })
        || trigger.controller_scope != crate::TriggerControllerScope::Any
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.step.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.object_filter.is_some()
        || trigger.observation_condition.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.condition_program.is_some()
    {
        return Err(invalid());
    }
    let program = catalog
        .program(draw.programs.resolution.ok_or_else(invalid)?)
        .ok_or_else(invalid)?;
    let decoder = ProgramDecoder::new(program)?;
    let [player, count] = decoder.proposal(ProposalKind::Draw)? else {
        return Err(invalid());
    };
    if player.value_type != ValueType::Player
        || program.parameters.as_slice() != [*player]
        || program.operations.len() != 3
        || !program.captures.is_empty()
        || decoder.number(*count)? != NumberExpr::Constant(1)
    {
        return Err(invalid());
    }
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens: vec![RulesTextToken::Text("Ravenous".to_owned())],
    }))
}
