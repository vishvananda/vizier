//! Typed optional player-counter costs and their explicitly bound reflexive payload.
use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, CounterKind, DefinitionCatalog,
    ResolutionPaymentCost, ResolutionPaymentOutcome, TriggerCapture, TriggerEventKind,
    TriggerPlayer, TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, ValueType};

#[must_use]
pub fn valid_child(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    let Some(trigger) = &ability.trigger else {
        return false;
    };
    ability.kind == AbilityKind::Triggered && trigger.event == TriggerEventKind::Reflexive
        && trigger.subject == TriggerSubject::Any && trigger.step.is_none()
        && trigger.from_zone.is_none() && trigger.to_zone.is_none()
        && trigger.additional_events.is_empty() && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none() && trigger.object_filter.is_none()
        && trigger.captures == [TriggerCapture::PaidCounterAmount]
        && ability.targets.is_empty() && ability.resolution_payment.is_none()
        && ability.resolution_number_choice.is_none()
        && ability.programs.resolution.and_then(|id|catalog.program(id))
            .and_then(|program|crate::rules_text::entry_other_damage_render::decode(program).ok())
            == Some(crate::NumberExpr::Variable(crate::NumberVariable::ChosenX))
        && catalog.abilities.iter().any(|parent| {
            parent.owner == ability.owner && parent.id != ability.id
                && parent.resolution_payment.as_ref().is_some_and(|payment|
                    matches!(payment.cost, ResolutionPaymentCost::PlayerCounters {reflexive_ordinal, minimum, ..}
                        if reflexive_ordinal == ability.ordinal && minimum > 0))
        })
}

#[must_use]
pub fn valid_parent(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    let Some(payment) = &ability.resolution_payment else {
        return false;
    };
    let ResolutionPaymentCost::PlayerCounters {
        counter,
        minimum,
        reflexive_ordinal,
    } = payment.cost
    else {
        return false;
    };
    let Some(trigger) = &ability.trigger else {
        return false;
    };
    let Some(child) = catalog
        .ability_on_owner(ability.owner, reflexive_ordinal)
        .and_then(|id| catalog.ability(id))
    else {
        return false;
    };
    ability.kind == AbilityKind::Triggered && trigger.event == TriggerEventKind::ZoneChange
        && trigger.subject == TriggerSubject::Source && trigger.from_zone.is_none()
        && trigger.to_zone == Some(AbilityZone::Battlefield)
        && trigger.additional_events.is_empty() && trigger.captures.is_empty()
        && ability.targets.is_empty() && minimum > 0 && counter == CounterKind::Energy
        && payment.payer == TriggerPlayer::AbilityController
        && payment.effect_on == ResolutionPaymentOutcome::Paid && payment.alternate_program.is_none()
        && payment.preparation_program.and_then(|id|catalog.program(id)).and_then(gain_amount).is_some()
        && ability.programs.resolution.and_then(|id|catalog.program(id)).is_some_and(|program|
            program.kind == ProgramKind::TriggerResolution
            && matches!(program.parameters.as_slice(), [p] if p.value_type == ValueType::Object)
            && program.operations == [Operation::Return])
        && valid_child(child, catalog)
}

/// Read the existing shared energy counter proposal, without accepting extra effects.
#[must_use]
pub fn gain_amount(program: &vizier_rules::Program) -> Option<u32> {
    let [player] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::AsTarget { out: target, input },
        Operation::ConstInt {
            out: kind,
            value: kind_value,
        },
        Operation::ConstInt { out: amount, value },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::TriggerResolution
        && player.value_type == ValueType::Player
        && input == player
        && *kind_value == CounterKind::Energy.runtime_tag()
        && inputs.as_slice() == [*target, *kind, *amount]
        && *value > 0)
        .then(|| u32::try_from(*value).ok())
        .flatten()
}
