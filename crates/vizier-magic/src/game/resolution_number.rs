use super::query::RulesQuery;
use vizier_content_magic::{
    AbilityDefinition, ResolutionNumberChoiceDefinition, ResolutionNumberExpression,
};
use vizier_core::CheckedI64;

use super::{EngineFault, PendingVariable};
use crate::state::{ObjectReference, StackAbilityState, StackChoices, VariableId};

#[derive(Clone, Copy)]
pub(super) struct NumberInputs<'a> {
    pub choices: &'a StackChoices,
    pub activation_choices: Option<&'a StackChoices>,
    pub source: Option<&'a ObjectReference>,
    pub captured: Option<&'a [crate::state::TypedValue]>,
}

pub(super) fn choice<'a>(
    engine: impl Into<RulesQuery<'a>>,
    ability: &StackAbilityState,
) -> Result<Option<PendingVariable>, EngineFault> {
    let engine = engine.into();
    let definition = engine
        .pack
        .catalog()
        .ability(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let Some(choice) = &definition.resolution_number_choice else {
        return Ok(None);
    };
    let choices = StackChoices::default();
    let inputs = NumberInputs {
        choices: &choices,
        activation_choices: Some(&ability.choices),
        source: Some(&ability.source),
        captured: Some(&ability.captured),
    };
    pending_choice(engine, choice, inputs)
}

pub(super) fn spell_choice<'a>(
    engine: impl Into<RulesQuery<'a>>,
    definition: &AbilityDefinition,
    choices: &StackChoices,
) -> Result<Option<PendingVariable>, EngineFault> {
    let Some(choice) = &definition.resolution_number_choice else {
        return Ok(None);
    };
    pending_choice(
        engine,
        choice,
        NumberInputs {
            choices,
            activation_choices: None,
            source: None,
            captured: None,
        },
    )
}

fn pending_choice<'a>(
    engine: impl Into<RulesQuery<'a>>,
    choice: &ResolutionNumberChoiceDefinition,
    inputs: NumberInputs<'_>,
) -> Result<Option<PendingVariable>, EngineFault> {
    let engine = engine.into();
    let minimum =
        evaluate(engine, &choice.minimum, inputs).ok_or(EngineFault::InvalidInFlightVariables)?;
    let maximum =
        evaluate(engine, &choice.maximum, inputs).ok_or(EngineFault::InvalidInFlightVariables)?;
    if minimum < 0 || maximum < minimum {
        return Err(EngineFault::InvalidInFlightVariables);
    }
    Ok(Some(PendingVariable {
        allowed_values: Vec::new(),
        id: VariableId(u32::from(choice.variable)),
        minimum: CheckedI64::new(minimum),
        maximum: CheckedI64::new(maximum),
    }))
}

pub(super) fn evaluate<'a>(
    engine: impl Into<RulesQuery<'a>>,
    expression: &ResolutionNumberExpression,
    inputs: NumberInputs<'_>,
) -> Option<i64> {
    let engine = engine.into();
    evaluate_nested(engine, expression, inputs, 0)
}

fn evaluate_nested<'a>(
    engine: impl Into<RulesQuery<'a>>,
    expression: &ResolutionNumberExpression,
    inputs: NumberInputs<'_>,
    depth: u8,
) -> Option<i64> {
    let engine = engine.into();
    if depth >= 8 {
        return None;
    }
    match expression {
        ResolutionNumberExpression::SourcePower => {
            super::evaluator::RuntimeQueries::object_power(&engine, inputs.source?)
        }
        ResolutionNumberExpression::OpponentsDamageThisTurn => {
            let player =
                super::evaluator::RuntimeQueries::object_controller(&engine, inputs.source?)?;
            super::bloodthirst::opponents_damage(engine, player).ok()
        }
        ResolutionNumberExpression::Constant(value) => Some(*value),
        ResolutionNumberExpression::ResolutionVariable { variable } => inputs
            .choices
            .variables
            .get(&VariableId(u32::from(*variable)))
            .map(|value| value.get()),
        ResolutionNumberExpression::ActivationVariable { variable } => inputs
            .activation_choices?
            .variables
            .get(&VariableId(u32::from(*variable)))
            .filter(|value| **value >= CheckedI64::ZERO)
            .map(|value| value.get()),
        ResolutionNumberExpression::SourceCharacteristicCount { count } => {
            super::evaluator::RuntimeQueries::object_characteristic_count(
                &engine,
                inputs.source?,
                count.runtime_tag(),
            )
        }
        ResolutionNumberExpression::SourceCounterCount { counter } => {
            let Some(ObjectReference::Live(source)) = inputs.source else {
                return Some(0);
            };
            Some(
                engine.object(*source)
                    .filter(|object| !matches!(&object.role, crate::state::ObjectRole::Permanent(permanent) if permanent.phased_out))
                    .and_then(|object| {
                        object
                            .counters
                            .get(&super::source_counter::kind_id(*counter))
                    })
                    .copied()
                    .unwrap_or(CheckedI64::ZERO)
                    .get(),
            )
        }
        // Spell X is bound directly as a typed resolution-program parameter.
        ResolutionNumberExpression::AnnouncedSpellX
        | ResolutionNumberExpression::ControllerDevotion { .. }
        | ResolutionNumberExpression::EmergeSacrificeToughness { .. } => None,
        ResolutionNumberExpression::ObjectManaValue { object_index } => {
            let index = usize::from(*object_index);
            let captured = inputs.captured.and_then(|values| {
                values
                    .iter()
                    .filter_map(|value| match value {
                        crate::state::TypedValue::Object(reference) => Some(reference),
                        _ => None,
                    })
                    .nth(index)
            });
            let object = captured.or_else(|| inputs.choices.ordered_objects.get(index))?;
            engine
                .object_reference_mana_value(object)
                .map(CheckedI64::get)
        }
        ResolutionNumberExpression::SubtractFloorZero {
            minuend,
            subtrahend,
        } => Some(
            evaluate_nested(engine, minuend, inputs, depth + 1)?
                .checked_sub(evaluate_nested(engine, subtrahend, inputs, depth + 1)?)?
                .max(0),
        ),
    }
}
