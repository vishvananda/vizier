//! Decode source combat damage counters from typed trigger metadata and proposals.
use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::misc_render::resolution_program;
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, NumberExpr,
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let error = RulesTextErrorKind::InvalidProgramShape("source combat damage counter trigger");
    let trigger = ability.trigger.as_ref().ok_or(error.clone())?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::Damage
        || trigger.subject != TriggerSubject::SourceCombatDamage
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter != Some(crate::TargetPredicate::Player)
        || trigger.exclude_source
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || !ability.targets.is_empty()
    {
        return Err(error);
    }
    let program = resolution_program(catalog, ability)?;
    let [
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::ConstInt { out: counter, .. },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(error);
    };
    let [source_parameter] = program.parameters.as_slice() else {
        return Err(error);
    };
    if inputs.as_slice() != [*source_parameter, *counter, *amount] || !program.captures.is_empty() {
        return Err(error);
    }
    let decoder = ProgramDecoder::new(program)?;
    let [source, _, _] = decoder.unique_proposal(ProposalKind::CounterChange)? else {
        return Err(error);
    };
    let change = decoder.counter_change()?;
    if program.kind != ProgramKind::TriggerResolution
        || program.parameters.as_slice() != [*source]
        || source.value_type != ValueType::Target
        || change.amount != Some(NumberExpr::Constant(1))
        || !change.counter.source_name().starts_with('+')
    {
        return Err(error);
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever this creature deals combat damage to a player, put a ");
    output.token(RulesTextToken::Counter(change.counter));
    output.text(" on it.");
    Ok(output.finish())
}
