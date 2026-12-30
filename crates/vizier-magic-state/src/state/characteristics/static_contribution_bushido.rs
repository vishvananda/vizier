//! The affected object's layer-six bushido value for power/toughness counts.
use super::super::{CharacteristicError, CharacteristicRules, derive_before_power_toughness};
use crate::state::MagicState;
use vizier_content_magic::{BushidoAmount, DefinitionCatalog};
use vizier_core::{CheckedI64, ObjectId};

pub(super) fn count(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<CheckedI64, CharacteristicError> {
    let current = derive_before_power_toughness(state, catalog, rules, object)?;
    let values = current.abilities.iter().map(|id| {
        let ability = catalog
            .ability(*id)
            .ok_or(CharacteristicError::UnknownAbility)?;
        match catalog
            .bushido_amount(ability)
            .map_err(|_| CharacteristicError::UnknownEffectOperation)?
        {
            None => Ok(None),
            Some(BushidoAmount::Fixed(amount)) => Ok(Some(i64::from(amount))),
            Some(BushidoAmount::AttackingCreatures) => {
                let game = state
                    .objects()
                    .get(object)
                    .and_then(|record| state.instances.get(record.game))
                    .ok_or(CharacteristicError::UnknownObject)?;
                // Combat membership drops attackers that leave combat (rule 506.5).
                let attackers = game
                    .flows
                    .iter()
                    .filter_map(|(_, flow)| flow.combat.as_ref())
                    .flat_map(|combat| combat.attackers.iter())
                    .count();
                i64::try_from(attackers)
                    .map(Some)
                    .map_err(|_| CharacteristicError::NumericOverflow)
            }
        }
    });
    sum(values).map(CheckedI64::new)
}

fn sum(
    values: impl IntoIterator<Item = Result<Option<i64>, CharacteristicError>>,
) -> Result<i64, CharacteristicError> {
    values.into_iter().try_fold(0_i64, |total, value| {
        total
            .checked_add(value?.unwrap_or(0))
            .ok_or(CharacteristicError::NumericOverflow)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_each_present_instance_and_ignores_other_abilities() {
        assert_eq!(
            sum([Ok(Some(2)), Ok(None), Ok(Some(2)), Ok(Some(3))]),
            Ok(7)
        );
        assert_eq!(sum([]), Ok(0));
        assert_eq!(
            sum([Ok(Some(i64::MAX)), Ok(Some(1))]),
            Err(CharacteristicError::NumericOverflow)
        );
    }

    #[test]
    fn refuses_missing_ability_definitions() {
        assert_eq!(
            sum([Ok(Some(1)), Err(CharacteristicError::UnknownAbility)]),
            Err(CharacteristicError::UnknownAbility)
        );
    }
}
