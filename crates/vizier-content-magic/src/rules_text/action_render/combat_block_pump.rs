//! Source-only combat pumps share one typed continuous-effect decoder.
use super::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog, DurationKind,
    NumberExpr, ProgramDecoder, RulesTextErrorKind, RulesTextToken, StaticOperation, TokenBuilder,
    TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerControllerScope,
    TriggerEventKind, TriggerSubject, ValueType, append_power_toughness_modifier,
    decode_static_operation, object_subject, resolution_program,
};

pub(in crate::rules_text) fn decode_source_pump(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<(NumberExpr, NumberExpr), RulesTextErrorKind> {
    decode(
        catalog,
        ability,
        TriggerEventKind::BecomesBlocking,
        &[TriggerEventKind::BecomesBlocked],
    )
}

/// Exact intrinsic Bushido graph, independent of its printed keyword metadata.
#[must_use]
pub fn decode_bushido(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> Option<i64> {
    if !crate::ability_contract::unstaged_metadata(ability)
        || ability.kind != AbilityKind::Triggered
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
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
        decode_source_pump(catalog, ability).ok()?
    else {
        return None;
    };
    (power >= 0 && power == toughness).then_some(power)
}

pub(in crate::rules_text) fn render_source_pump(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let values = decode_source_pump(catalog, ability)?;
    Ok(render(
        catalog,
        face,
        values,
        " blocks or becomes blocked, it gets ",
    ))
}

pub(in crate::rules_text) fn render_blocked_pump(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_single_event(
        catalog,
        face,
        ability,
        TriggerEventKind::BecomesBlocked,
        " becomes blocked, it gets ",
    )
}

pub(in crate::rules_text) fn render_blocking_pump(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_single_event(
        catalog,
        face,
        ability,
        TriggerEventKind::BecomesBlocking,
        " blocks, it gets ",
    )
}

fn render_single_event(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    event: TriggerEventKind,
    verb: &str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || ability.active_zones.zones != [AbilityZone::Battlefield]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat pump ability",
        ));
    }
    let values = decode(catalog, ability, event, &[])?;
    Ok(render(catalog, face, values, verb))
}

fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    (power, toughness): (NumberExpr, NumberExpr),
    verb: &str,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(object_subject(catalog, face, false));
    output.text(verb);
    append_power_toughness_modifier(&mut output, power, toughness);
    output.text(" until end of turn.");
    output.finish()
}

fn decode(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    event: TriggerEventKind,
    additional_events: &[TriggerEventKind],
) -> Result<(NumberExpr, NumberExpr), RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source combat pump trigger",
        ))?;
    if trigger.event != event
        || trigger.additional_events != additional_events
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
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
    decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    decoder.require_capture(target_capture, ValueType::Object)?;
    let power = decoder.captured_number(power_capture)?;
    let toughness = decoder.captured_number(toughness_capture)?;
    Ok((power, toughness))
}
