//! CR 702.153: announce X, then pay with a creature of at least that power.
use super::{EngineFault, MagicEngine, PendingVariable, in_flight::InFlightSubject};
use crate::state::{GameInt, ObjectRole, ObjectState, StackChoices, VariableId};
use vizier_content_magic::{
    AdditionalCostDefinition, NumberExpr, TargetComparison, TargetNumericComparison,
    TargetNumericValue, TargetObjectRole, TargetPredicate,
};
use vizier_core::{CheckedI64, PlayerId};

#[derive(Clone, Copy)]
pub(super) enum Cost {
    Fixed(u16),
    Variable,
}

impl Cost {
    pub(super) fn additional(
        self,
        engine: &MagicEngine,
        choices: &StackChoices,
    ) -> Option<AdditionalCostDefinition> {
        match self {
            Self::Fixed(power) => Some(AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(
                power,
            )),
            Self::Variable => {
                let power = choices.variables.get(&VariableId(0))?.get();
                if power < 0 {
                    return None;
                }
                Some(AdditionalCostDefinition::SacrificePermanent(
                    TargetPredicate::ObjectNumericComparison(TargetNumericComparison {
                        role: TargetObjectRole::Permanent,
                        required_types: vec![
                            engine
                                .pack
                                .catalog()
                                .registries
                                .card_types
                                .id_for("Creature")?,
                        ],
                        value: TargetNumericValue::Power,
                        comparison: TargetComparison::GreaterThanOrEqual,
                        operand: NumberExpr::Constant(power),
                    }),
                ))
            }
        }
    }
}

pub(super) fn is_variable(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    matches!(
        super::casualty::cost_for_subject(engine, subject),
        Some(Cost::Variable)
    )
}

pub(super) fn variable_range(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> Result<Option<PendingVariable>, EngineFault> {
    let maximum = engine
        .objects_in(engine.location(crate::state::ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| super::casualty::matches(engine, player, 0, *object))
        .filter_map(|object| engine.power(object).map(CheckedI64::get))
        .max();
    let Some(mut maximum) = maximum else {
        return Ok(None);
    };
    if engine.subject_has_variable_cost(subject) {
        let Some(mana) = engine.payable_variable_range(player, subject)? else {
            return Ok(None);
        };
        maximum = maximum.min(mana.maximum.get());
    }
    Ok(Some(PendingVariable {
        allowed_values: Vec::new(),
        id: VariableId(0),
        minimum: CheckedI64::ZERO,
        maximum: CheckedI64::new(maximum),
    }))
}

/// CR 707.9: the exceptions become part of the new spell's copiable values.
pub(super) fn apply_copy_exception(engine: &MagicEngine, object: &mut ObjectState) -> Option<()> {
    let ObjectRole::Spell(spell) = &object.role else {
        return None;
    };
    let loyalty = *spell.choices.variables.get(&VariableId(0))?;
    if loyalty.get() < 0 {
        return None;
    }
    let crate::state::Representation::CardLike(card) = &mut object.representation else {
        return None;
    };
    let values = &mut card.copy.as_mut()?.copiable;
    values.loyalty = Some(GameInt::new(loyalty.get()));
    let legendary = engine
        .pack
        .catalog()
        .registries
        .supertypes
        .id_for("Legendary")?;
    values
        .type_line
        .supertypes
        .retain(|kind| *kind != legendary);
    Some(())
}

#[cfg(test)]
#[path = "casualty_variable_tests.rs"]
pub(crate) mod tests;
