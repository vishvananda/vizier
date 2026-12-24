//! Intrinsic attacker requirements are Magic combat characteristics.

use super::{
    CharacteristicError, CharacteristicRules, MagicState, derive_characteristics_shared,
    derive_without_static, matching_static_contributions, rule_contributions,
};
use vizier_content_magic::{DefinitionCatalog, StaticOperation};
use vizier_core::{ObjectId, PlayerId};

pub(crate) fn required_block_instances(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<usize, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        rule_contributions(state, catalog, rules, object, &current, |operation| {
            *operation == StaticOperation::MustBeBlockedIfAble
        })?
        .len(),
    )
}

/// The static requirements on a creature to attack or block (rules 508.1d,
/// 509.1c and 701.15).
#[derive(Default)]
pub(crate) struct CombatRequirements {
    /// The controllers of the sources that goad the creature.
    pub(crate) goaders: Vec<PlayerId>,
    /// The requirements to block in each combat.
    pub(crate) blocks: usize,
}

/// One pass over the contributions that match `object`. A guard that does not
/// hold states no requirement.
pub(crate) fn static_combat_requirements(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<CombatRequirements, CharacteristicError> {
    let mut requirements = CombatRequirements::default();
    let current = derive_characteristics_shared(state, catalog, rules, object)?;
    let mut query = super::CharacteristicQuery::reference(state, catalog, rules);
    for contribution in matching_static_contributions(state, catalog, rules, object, &current)? {
        let goads = contribution.operation == StaticOperation::Goaded;
        if !(goads || contribution.operation == StaticOperation::BlocksEachCombatIfAble)
            || !contribution.condition_holds(&mut query)?
        {
            continue;
        }
        if goads {
            requirements.goaders.push(contribution.source_controller);
        } else {
            requirements.blocks += 1;
        }
    }
    Ok(requirements)
}
