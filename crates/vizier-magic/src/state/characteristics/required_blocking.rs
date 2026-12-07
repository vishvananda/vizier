//! Intrinsic attacker requirements are Magic combat characteristics.

use super::{
    CharacteristicError, CharacteristicRules, MagicState, derive_without_static,
    matching_static_contributions,
};
use vizier_content_magic::{DefinitionCatalog, StaticOperation};
use vizier_core::ObjectId;

pub(crate) fn required_block_instances(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<usize, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        matching_static_contributions(state, catalog, rules, object, &current)?
            .into_iter()
            .filter(|contribution| contribution.operation == StaticOperation::MustBeBlockedIfAble)
            .count(),
    )
}
