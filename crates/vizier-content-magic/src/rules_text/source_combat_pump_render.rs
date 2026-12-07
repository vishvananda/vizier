use vizier_rules::{DurationKind, ValueType};

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, NumberExpr,
    SourceTapCondition, StaticOperation, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
    decode_static_operation,
};

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, append_power_toughness_modifier, object_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};

/// Exact compiled shape of a constant source attack pump lasting until cleanup.
#[must_use]
pub fn decode_attacks_self_pump(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<(i64, i64)> {
    if !crate::ability_contract::unstaged_metadata(ability)
        || ability.kind != AbilityKind::Triggered
        || ability.active_zones.zones.as_slice() != [crate::AbilityZone::Battlefield]
        || ability.trigger.as_deref()?.event != TriggerEventKind::AttackersDeclared
        || ability.traits
            != std::collections::BTreeSet::from([crate::AbilityTrait::TriggeredAbility])
        || ability.captures.len() != 3
        || !ability.static_contributions.is_empty()
        || ability.programs
            != (crate::AbilityPrograms {
                resolution: ability.programs.resolution,
                continuous: ability.programs.continuous.clone(),
                ..crate::AbilityPrograms::default()
            })
    {
        return None;
    }
    let (NumberExpr::Constant(power), NumberExpr::Constant(toughness)) =
        pump_modifier(catalog, ability, None).ok()?
    else {
        return None;
    };
    Some((power, toughness))
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_with_duration(catalog, face, ability, None)
}

pub(super) fn render_unblocked_until_end_of_turn(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_with_duration(catalog, face, ability, Some(DurationKind::UntilEndOfTurn))
}

fn render_with_duration(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    requested_duration: Option<DurationKind>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let (power, toughness) = pump_modifier(catalog, ability, requested_duration.clone())?;
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source combat pump trigger",
        ))?;
    let duration =
        requested_duration.unwrap_or(if trigger.event == TriggerEventKind::AttackerUnblocked {
            DurationKind::UntilEndOfCombat
        } else {
            DurationKind::UntilEndOfTurn
        });
    let mut output = TokenBuilder::default();
    if trigger.event == TriggerEventKind::ExertedAsAttacker {
        output.text("You may exert ");
        output.extend(object_subject(catalog, face, false));
        output.text(" as it attacks. When you do, it gets ");
    } else {
        output.text("Whenever ");
        output.extend(object_subject(catalog, face, false));
        if trigger.event == TriggerEventKind::AttackerUnblocked {
            output.text(" attacks and isn't blocked, it gets ");
        } else {
            output.text(" attacks, it gets ");
        }
    }
    append_power_toughness_modifier(&mut output, power, toughness);
    output.text(match duration {
        DurationKind::UntilEndOfCombat => " until end of combat.",
        DurationKind::UntilEndOfTurn => " until end of turn.",
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source combat pump duration",
            ));
        }
    });
    Ok(output.finish())
}

pub(super) fn unblocked_until_end_of_turn_modifier(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<(NumberExpr, NumberExpr), RulesTextErrorKind> {
    pump_modifier(catalog, ability, Some(DurationKind::UntilEndOfTurn))
}

pub(super) fn pump_modifier(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    requested_duration: Option<DurationKind>,
) -> Result<(NumberExpr, NumberExpr), RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source combat pump trigger",
        ))?;
    let event_duration = match trigger.event {
        TriggerEventKind::AttackersDeclared | TriggerEventKind::ExertedAsAttacker => {
            DurationKind::UntilEndOfTurn
        }
        TriggerEventKind::AttackerUnblocked => DurationKind::UntilEndOfCombat,
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source attack pump event",
            ));
        }
    };
    if requested_duration.is_some() && trigger.event != TriggerEventKind::AttackerUnblocked {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unblocked source pump duration override",
        ));
    }
    let duration = requested_duration.unwrap_or(event_duration);
    if ability.kind != AbilityKind::Triggered
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::Source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source combat pump trigger axes",
        ));
    }
    captured_pump_modifier(catalog, ability, &duration)
}

pub(super) fn captured_pump_modifier(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    duration: &DurationKind,
) -> Result<(NumberExpr, NumberExpr), RulesTextErrorKind> {
    let [continuous_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source pump continuous contribution",
        ));
    };
    let continuous =
        catalog
            .program(*continuous_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered source pump contribution",
            ))?;
    let StaticOperation::ModifyCapturedPowerToughness {
        target_capture,
        power_capture,
        toughness_capture,
    } = decode_static_operation(continuous)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("typed source pump contribution"))?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured source power and toughness contribution",
        ));
    };
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    decoder.require_continuous_effect(duration)?;
    decoder.require_capture(target_capture, ValueType::Object)?;
    let power = decoder.captured_number(power_capture)?;
    let toughness = decoder.captured_number(toughness_capture)?;
    Ok((power, toughness))
}

fn resolution_program<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a vizier_rules::Program, RulesTextErrorKind> {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered resolution program",
        ))
}
