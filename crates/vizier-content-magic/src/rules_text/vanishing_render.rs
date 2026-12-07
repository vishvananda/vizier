//! Decode vanishing's complete entry/upkeep/last-removal composition.
use super::decode::ProgramDecoder;
use super::token::{RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefId, AbilityDefinition, AbilityKind, AbilityPrograms, AbilityZone, CounterKind,
    DefinitionCatalog, SourceTapCondition, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerControllerScope, TriggerEventKind, TriggerStep,
    TriggerSubject, ZoneChangeReasonFilter,
};
use vizier_rules::{
    ActionKind, IntegerComparison, Operation, Program, ProgramKind, QueryKind, ValueType,
};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(
        "vanishing entry, conditional upkeep and last-counter sacrifice",
    )
}

pub(super) fn render_group(
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let abilities = ids
        .iter()
        .map(|id| catalog.ability(*id).ok_or_else(invalid))
        .collect::<Result<Vec<_>, _>>()?;
    if !abilities.iter().any(|a| {
        catalog
            .registries
            .mechanics
            .get(a.mechanic)
            .map(|entry| entry.external_id.as_str())
            == Some("trigger.upkeep_remove_time_counter")
    }) {
        return Ok(None);
    }
    let (entry, upkeep, sacrifice) = match abilities.as_slice() {
        [entry, upkeep, sacrifice] => (Some(*entry), *upkeep, *sacrifice),
        [upkeep, sacrifice] => (None, *upkeep, *sacrifice),
        _ => return Err(invalid()),
    };
    for ability in &abilities {
        if !crate::ability_contract::unstaged_metadata(ability)
            || ability.owner != upkeep.owner
            || ability.ordinal != upkeep.ordinal
            || !ability.targets.is_empty()
            || !ability.captures.is_empty()
            || !ability.static_contributions.is_empty()
        {
            return Err(invalid());
        }
    }
    let count = entry
        .map(|ability| entry_count(catalog, ability))
        .transpose()?;
    validate_trigger(catalog, upkeep, false)?;
    validate_trigger(catalog, sacrifice, true)?;
    let suffix = count.map(|n| format!(" {n}")).unwrap_or_default();
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens: vec![RulesTextToken::Text(format!("Vanishing{suffix}"))],
    }))
}

fn entry_count(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<u32, RulesTextErrorKind> {
    if catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .map(|entry| entry.external_id.as_str())
        != Some("counter.entry_time_counters")
        || ability.kind != AbilityKind::Static
        || ability.trigger.is_some()
        || ability.programs
            != (AbilityPrograms {
                replacement: ability.programs.replacement,
                ..AbilityPrograms::default()
            })
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .replacement
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [source] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ConstInt {
            out: counter,
            value: 10,
        },
        Operation::ConstInt { out: amount, value },
        Operation::ApplyAction {
            kind: ActionKind::PutEntryCounters,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::Replacement
        || source.value_type != ValueType::Target
        || inputs.as_slice() != [*source, *counter, *amount]
        || !program.captures.is_empty()
    {
        return Err(invalid());
    }
    u32::try_from(*value).map_err(|_| invalid())
}

fn validate_trigger(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    last: bool,
) -> Result<(), RulesTextErrorKind> {
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let (event, step, subject, mechanic) = if last {
        (
            TriggerEventKind::LastCounterRemoved(CounterKind::Time),
            None,
            TriggerSubject::Source,
            "trigger.last_time_counter_sacrifice",
        )
    } else {
        (
            TriggerEventKind::StepOrPhase,
            Some(TriggerStep::Upkeep),
            TriggerSubject::Any,
            "trigger.upkeep_remove_time_counter",
        )
    };
    if catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .map(|entry| entry.external_id.as_str())
        != Some(mechanic)
        || ability.kind != AbilityKind::Triggered
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || trigger.event != event
        || trigger.step != step
        || trigger.subject != subject
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || ability.programs
            != (AbilityPrograms {
                resolution: ability.programs.resolution,
                condition: ability.programs.condition,
                ..AbilityPrograms::default()
            })
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if program.kind != ProgramKind::TriggerResolution || !program.captures.is_empty() {
        return Err(invalid());
    }
    let decoder = ProgramDecoder::new(program)?;
    if last {
        let source = decoder.sacrificed_target()?;
        if program.parameters != [source] || trigger.condition_program.is_some() {
            return Err(invalid());
        }
    } else {
        let change = decoder.counter_change()?;
        if change.counter != CounterKind::Time
            || change.amount != Some(crate::NumberExpr::Constant(-1))
            || change.maximum_total.is_some()
            || change.history_count
            || change.target_mana_value
            || program.parameters.len() != 1
            || program.parameters[0].value_type != ValueType::Target
        {
            return Err(invalid());
        }
        let id = trigger.condition_program.ok_or_else(invalid)?;
        if ability.programs.condition != Some(id) {
            return Err(invalid());
        }
        validate_condition(catalog.program(id).ok_or_else(invalid)?)?;
    }
    Ok(())
}

fn validate_condition(program: &Program) -> Result<(), RulesTextErrorKind> {
    let [source, controller] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::AsTarget { out: target, input },
        Operation::ConstInt {
            out: counter,
            value: 10,
        },
        Operation::Query {
            out: current,
            kind: QueryKind::ObjectCounterCount,
            inputs,
        },
        Operation::ConstInt {
            out: threshold,
            value: 1,
        },
        Operation::CompareInt {
            out: holds,
            left,
            right,
            comparison: IntegerComparison::GreaterThanOrEqual,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::TriggerCondition
        || !program.captures.is_empty()
        || source.value_type != ValueType::Object
        || controller.value_type != ValueType::Player
        || input != source
        || inputs.as_slice() != [*target, *counter]
        || left != current
        || right != threshold
        || condition != holds
        || !then_operations.is_empty()
        || else_operations.as_slice() != [Operation::Fail { code: 1 }]
    {
        return Err(invalid());
    }
    Ok(())
}
