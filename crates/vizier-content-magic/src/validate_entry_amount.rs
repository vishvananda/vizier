use crate::{
    AbilityDefinition, AbilityZone, DefinitionCatalog, TriggerCapture, TriggerDefinition,
    TriggerEventKind, TriggerSubject,
};
use vizier_rules::ValueType;
pub(super) fn valid_capture(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    trigger: &TriggerDefinition,
) -> bool {
    if trigger.entry_target_payment().is_some() {
        return valid_target_payment(ability, catalog);
    }
    if trigger.captures != [TriggerCapture::TimesKicked]
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.intervening_condition.is_some()
    {
        return false;
    }
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    // One integer for the count, which the entry supplies.
    let types = program
        .parameters
        .iter()
        .map(|parameter| parameter.value_type);
    types.clone().filter(|kind| *kind == ValueType::Int).count() == 1
        && types.into_iter().all(|kind| {
            matches!(
                kind,
                ValueType::Player | ValueType::Target | ValueType::Definition | ValueType::Int
            )
        })
}

/// The captured number is consumed by a target comparison, with no other
/// event amount in the program or a mode.
fn valid_target_payment(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    use crate::{TargetObjectDomain, TargetPredicate};
    let [group] = ability.targets.as_slice() else {
        return false;
    };
    let TargetPredicate::ObjectMatching {
        domain:
            TargetObjectDomain::Permanent
            | TargetObjectDomain::Graveyard
            | TargetObjectDomain::ControllerGraveyard,
        inputs,
        predicate,
    } = &group.predicate
    else {
        return false;
    };
    ability.mode_choice.is_none()
        && mana_value_limit(predicate, inputs)
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| {
                program.kind == vizier_rules::ProgramKind::TriggerResolution
                    && program.parameters.iter().all(|parameter| {
                        matches!(
                            parameter.value_type,
                            ValueType::Target | ValueType::Player | ValueType::Object
                        )
                    })
            })
}

fn mana_value_limit(
    predicate: &vizier_rules::ObjectPredicate,
    inputs: &[crate::TargetPredicateInput],
) -> bool {
    use vizier_rules::{IntegerComparison, ObjectNumber, ObjectPredicate};
    if let ObjectPredicate::All(parts) = predicate {
        return parts.iter().any(|part| mana_value_limit(part, inputs));
    }
    matches!(predicate, ObjectPredicate::CompareInput {
        number: ObjectNumber::ManaValue,
        comparison: IntegerComparison::LessThanOrEqual,
        input,
    } if inputs.get(usize::from(*input)) == Some(&crate::TargetPredicateInput::EventAmount))
}
