//! Decode the attack, intervening toughness bound and source counter together.
use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, object_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, CounterKind, DefinitionCatalog,
    NumberExpr, SourceTapCondition, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("source attack toughness counter");
    let trigger = ability.trigger.as_deref().ok_or_else(invalid)?;
    let condition = trigger
        .condition_program
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let Some(Operation::ConstInt { value: maximum, .. }) = condition.operations.get(1) else {
        return Err(invalid());
    };
    let expected = TriggerDefinition {
        event: TriggerEventKind::AttackersDeclared,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: TriggerActivationCostFilter::Any,
        activation_kind_filter: TriggerActivationKindFilter::Any,
        condition_program: trigger.condition_program,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::Source,
        captures: Vec::new(),
        observation_condition: None,
    };
    if *condition != crate::source_toughness_condition::program(*maximum)
        || *trigger != expected
        || ability.kind != AbilityKind::Triggered
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || !crate::ability_contract::unstaged_metadata(ability)
        || !ability.targets.is_empty()
        || !ability.static_contributions.is_empty()
        || !ability.captures.is_empty()
        || ability.programs
            != (crate::AbilityPrograms {
                resolution: ability.programs.resolution,
                condition: trigger.condition_program,
                ..crate::AbilityPrograms::default()
            })
    {
        return Err(invalid());
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let decoder = ProgramDecoder::new(program)?;
    let [source] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::ConstInt {
            out: counter,
            value,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if source.value_type != ValueType::Target
        || *value != CounterKind::PlusOnePlusOne.runtime_tag()
        || inputs.as_slice() != [*source, *counter, *amount]
        || program.kind != ProgramKind::TriggerResolution
        || decoder.counter_change()?.amount != Some(NumberExpr::Constant(1))
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(object_subject(catalog, face, false));
    output.text(format!(
        " attacks, if its toughness is {maximum} or less, put a +1/+1 counter on it."
    ));
    Ok(output.finish())
}
