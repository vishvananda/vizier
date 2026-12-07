//! Reconstruct graft only from its complete typed entry/move pair.
use super::token::{RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefId, AbilityKind, AbilityTrait, AbilityZone, CounterKind, DefinitionCatalog,
    StaticOperation, TargetPredicate, TriggerDefinition, TriggerEventKind, TriggerSubject,
};

pub(super) fn render_group(
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let name = |id| {
        catalog
            .ability(id)
            .and_then(|a| super::artifact_animation_render::mechanic_name(catalog, a))
    };
    if !ids
        .iter()
        .any(|id| name(*id) == Some("keyword.graft.entry"))
    {
        return Ok(None);
    }
    let invalid = || RulesTextErrorKind::InvalidProgramShape("graft entry/move contract");
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    let expected = TriggerDefinition {
        event: TriggerEventKind::ZoneChange,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: crate::SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        condition_program: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: Some(AbilityZone::Battlefield),
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: Some(TargetPredicate::PermanentTypes(vec![creature])),
        controller_scope: crate::TriggerControllerScope::Any,
        exclude_source: true,
        subject: TriggerSubject::Any,
        captures: Vec::new(),
        observation_condition: None,
    };
    let mut tokens = Vec::new();
    let (pairs, remainder) = ids.as_chunks::<2>();
    if !remainder.is_empty() {
        return Err(invalid());
    }
    for pair in pairs {
        let entry = catalog.ability(pair[0]).ok_or_else(invalid)?;
        let movement = catalog.ability(pair[1]).ok_or_else(invalid)?;
        if entry.owner != movement.owner
            || entry.kind != AbilityKind::Static
            || movement.kind != AbilityKind::Triggered
            || name(pair[0]) != Some("keyword.graft.entry")
            || name(pair[1]) != Some("keyword.graft.move")
            || entry.active_zones.zones != [AbilityZone::Battlefield]
            || movement.active_zones.zones != [AbilityZone::Battlefield]
            || entry.activation.is_some()
            || movement.activation.is_some()
            || !entry.targets.is_empty()
            || !movement.targets.is_empty()
            || entry.trigger.is_some()
            || movement.trigger.as_deref() != Some(&expected)
            || movement.traits
                != [
                    AbilityTrait::TriggeredAbility,
                    AbilityTrait::OptionalResolution,
                ]
                .into()
            || !crate::ability_contract::unstaged_metadata(entry)
            || !crate::ability_contract::unstaged_metadata(movement)
            || !entry.captures.is_empty()
            || !movement.captures.is_empty()
            || !entry.static_contributions.is_empty()
            || !movement.static_contributions.is_empty()
        {
            return Err(invalid());
        }
        let program = entry
            .programs
            .replacement
            .and_then(|id| catalog.program(id))
            .ok_or_else(invalid)?;
        let StaticOperation::EntersWithCounters {
            counter: CounterKind::PlusOnePlusOne,
            count,
        } = crate::decode_static_operation(program).map_err(|_| invalid())?
        else {
            return Err(invalid());
        };
        if movement.programs
            != (crate::AbilityPrograms {
                resolution: movement.programs.resolution,
                ..Default::default()
            })
            || entry.programs
                != (crate::AbilityPrograms {
                    replacement: entry.programs.replacement,
                    ..Default::default()
                })
            || movement
                .programs
                .resolution
                .and_then(|id| catalog.program(id))
                != Some(&crate::counter_move_program(CounterKind::PlusOnePlusOne, 1))
        {
            return Err(invalid());
        }
        let keyword = if tokens.is_empty() { "Graft" } else { "graft" };
        if !tokens.is_empty() {
            tokens.push(RulesTextToken::Text(", ".into()));
        }
        tokens.push(RulesTextToken::Text(format!("{keyword} {count}")));
    }
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens,
    }))
}
