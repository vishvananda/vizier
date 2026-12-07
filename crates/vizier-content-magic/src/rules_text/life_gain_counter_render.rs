//! Decode life-gain triggers from their event metadata and counter proposal.
use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, source_subject};
use super::misc_render::resolution_program;
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, NumberExpr,
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let error = RulesTextErrorKind::InvalidProgramShape("life-gain source counter trigger");
    let trigger = ability.trigger.as_ref().ok_or(error.clone())?;
    let sacrificed_type = match (
        &trigger.event,
        trigger.from_zone,
        trigger.to_zone,
        trigger.zone_change_reason,
        &trigger.object_filter,
    ) {
        (TriggerEventKind::LifeGain, None, None, crate::ZoneChangeReasonFilter::Any, None) => None,
        (
            TriggerEventKind::ZoneChange,
            Some(crate::AbilityZone::Battlefield),
            None,
            crate::ZoneChangeReasonFilter::Sacrifice,
            Some(crate::TargetPredicate::PermanentTypes(types)),
        ) => {
            let [kind] = types.as_slice() else {
                return Err(error);
            };
            Some(
                catalog
                    .registries
                    .card_types
                    .get(*kind)
                    .ok_or(error.clone())?
                    .external_id
                    .to_ascii_lowercase(),
            )
        }
        _ => return Err(error),
    };
    if ability.kind != AbilityKind::Triggered
        || trigger.subject != TriggerSubject::Any
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.step.is_some()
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
        || !matches!(
            change.counter,
            crate::CounterKind::PlusOnePlusOne | crate::CounterKind::PlusTwoPlusTwo
        )
    {
        return Err(error);
    }
    let mut output = TokenBuilder::default();
    if let Some(kind) = sacrificed_type {
        output.text("Whenever you sacrifice ");
        output.text(
            if kind
                .chars()
                .next()
                .is_some_and(|c| matches!(c, 'a' | 'e' | 'i' | 'o' | 'u'))
            {
                "an "
            } else {
                "a "
            },
        );
        output.text(kind);
        output.text(", put a ");
    } else {
        output.text("Whenever you gain life, put a ");
    }
    output.token(RulesTextToken::Counter(change.counter));
    output.text(" on ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(".");
    Ok(output.finish())
}
