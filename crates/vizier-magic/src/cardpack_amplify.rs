//! Collect each separate printed amplify instance from typed replacement programs.
use super::CardPack;
use vizier_content_magic::{AbilityDefId, StaticOperation};
impl CardPack {
    pub(crate) fn amplify_multipliers(&self, abilities: &[AbilityDefId]) -> Vec<u32> {
        abilities
            .iter()
            .filter_map(|id| {
                let ability = self.catalog.ability(*id)?;
                match self.replacement_operation(ability)? {
                    StaticOperation::Amplify { multiplier } => Some(multiplier),
                    _ => None,
                }
            })
            .collect()
    }
}
