use crate::{
    AbilityDefinition, AbilityKind, DefinitionCatalog, ManaSymbol, ResolutionNumberExpression,
};
use vizier_rules::{ProgramKind, ValueType};

pub(super) fn valid_choice(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    let Some(choice) = &ability.resolution_number_choice else {
        return true;
    };
    let activation_has_x = ability
        .activation
        .as_ref()
        .and_then(|activation| activation.mana_cost)
        .and_then(|cost| catalog.cost(cost))
        .is_some_and(|cost| cost.symbols.contains(&ManaSymbol::Variable));
    let spell_object_mana_value_choice = ability.kind == AbilityKind::Spell
        && matches!(
            choice.maximum,
            ResolutionNumberExpression::ObjectManaValue { .. }
        );
    (matches!(
        ability.kind,
        AbilityKind::Activated | AbilityKind::Triggered
    ) || spell_object_mana_value_choice)
        && (ability
            .activation
            .as_ref()
            .is_none_or(|activation| !activation.is_mana_ability)
            || ability.activation_time_source_counter_payment().is_some())
        && ability.resolution_payment.as_ref().is_none_or(|payment| {
            matches!(
                payment.cost,
                crate::ResolutionPaymentCost::SourceCounters { .. }
            ) && valid_counter_payment(ability)
        })
        && ability.resolution_sacrifice.is_none()
        && ability.resolution_object_choice.is_none()
        && ability.resolution_objects.is_empty()
        && ability.mode_choice.is_none()
        && (!activation_has_x || choice.variable != 0)
        && valid_bound(&choice.minimum, activation_has_x, false, 0)
        && valid_bound(
            &choice.maximum,
            activation_has_x,
            spell_object_mana_value_choice,
            0,
        )
        && match (&choice.minimum, &choice.maximum) {
            (
                ResolutionNumberExpression::Constant(minimum),
                ResolutionNumberExpression::Constant(maximum),
            ) => minimum <= maximum,
            _ => true,
        }
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| {
                matches!(
                    program.kind,
                    ProgramKind::Resolution | ProgramKind::TriggerResolution
                ) && program
                    .parameters
                    .iter()
                    .filter(|parameter| parameter.value_type == ValueType::Int)
                    .count()
                    <= 1 + usize::from(names_counted_color(ability))
                    && (program
                        .parameters
                        .iter()
                        .any(|parameter| parameter.value_type == ValueType::Int)
                        || valid_counter_payment(ability))
            })
}

/// A mana ability names the color beside the number of counters that its
/// activation removes.
fn names_counted_color(ability: &AbilityDefinition) -> bool {
    ability
        .activation
        .as_ref()
        .is_some_and(|activation| !activation.mana_kind_choices.is_empty())
        && ability.activation_time_source_counter_payment().is_some()
}

fn valid_bound(
    expression: &ResolutionNumberExpression,
    activation_has_x: bool,
    allow_object_mana_value: bool,
    depth: u8,
) -> bool {
    if depth >= 8 {
        return false;
    }
    match expression {
        ResolutionNumberExpression::Constant(value) => *value >= 0,
        ResolutionNumberExpression::ActivationVariable { variable } => {
            activation_has_x && *variable == 0
        }
        ResolutionNumberExpression::SourcePower
        | ResolutionNumberExpression::SourceCounterCount { .. }
        | ResolutionNumberExpression::OpponentsDamageThisTurn
        | ResolutionNumberExpression::SourceCharacteristicCount { .. } => true,
        ResolutionNumberExpression::ObjectManaValue { object_index } => {
            allow_object_mana_value && *object_index < vizier_rules::MAXIMUM_BOUNDED_ITEMS
        }
        ResolutionNumberExpression::ControllerDevotion { .. }
        | ResolutionNumberExpression::ResolutionVariable { .. }
        | ResolutionNumberExpression::AnnouncedSpellX
        | ResolutionNumberExpression::EmergeSacrificeToughness { .. } => false,
        ResolutionNumberExpression::SubtractFloorZero {
            minuend,
            subtrahend,
        } => {
            valid_bound(
                minuend,
                activation_has_x,
                allow_object_mana_value,
                depth + 1,
            ) && valid_bound(
                subtrahend,
                activation_has_x,
                allow_object_mana_value,
                depth + 1,
            )
        }
    }
}

pub(super) fn valid_object_payment(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
) -> bool {
    let Some(payment) = &ability.resolution_payment else {
        return false;
    };
    matches!(
        ability.kind,
        AbilityKind::Triggered | AbilityKind::Activated
    ) && ability
        .activation
        .as_ref()
        .is_none_or(|activation| !activation.is_mana_ability)
        && payment.payer == crate::TriggerPlayer::AbilityController
        && match &payment.cost {
            crate::ResolutionPaymentCost::MoveSelectedPermanents {
                exact_source_counter: Some(_),
                ..
            } => payment.preparation_program.is_some() && payment.alternate_program.is_some(),
            _ => payment.preparation_program.is_none(),
        }
        && ability.resolution_number_choice.is_none()
        && ability.resolution_sacrifice.is_none()
        && ability.resolution_object_choice.is_none()
        && ability.resolution_objects.is_empty()
        && ability.mode_choice.is_none()
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| {
                program
                    .parameters
                    .iter()
                    .filter(|parameter| parameter.value_type == ValueType::Int)
                    .count()
                    <= 1
            })
}

pub(super) fn valid_counter_payment(ability: &AbilityDefinition) -> bool {
    use crate::{ResolutionPaymentCost, ResolutionPaymentOutcome, TriggerPlayer};
    let Some(payment) = &ability.resolution_payment else {
        return false;
    };
    let ResolutionPaymentCost::SourceCounters { counter, amount } = &payment.cost else {
        return false;
    };
    matches!(
        ability.kind,
        AbilityKind::Triggered | AbilityKind::Activated
    ) && (ability
        .activation
        .as_ref()
        .is_none_or(|activation| !activation.is_mana_ability)
        || ability.activation_time_source_counter_payment().is_some())
        && payment.payer == TriggerPlayer::AbilityController
        && payment.effect_on == ResolutionPaymentOutcome::Paid
        && payment.preparation_program.is_none()
        && payment.alternate_program.is_none()
        && ability.resolution_sacrifice.is_none()
        && ability.resolution_object_choice.is_none()
        && ability.resolution_objects.is_empty()
        && ability.mode_choice.is_none()
        && match amount {
            ResolutionNumberExpression::Constant(amount) => {
                *amount > 0 && ability.resolution_number_choice.is_none()
            }
            ResolutionNumberExpression::ResolutionVariable { variable } => ability
                .resolution_number_choice
                .as_ref()
                .is_some_and(|choice| {
                    choice.variable == *variable
                        && choice.minimum == ResolutionNumberExpression::Constant(0)
                        && choice.maximum
                            == ResolutionNumberExpression::SourceCounterCount { counter: *counter }
                }),
            _ => false,
        }
}
