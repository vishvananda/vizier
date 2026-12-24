//! Collect each separate printed devour instance from typed replacement programs.
use super::CardPack;
use vizier_content_magic::{AbilityDefId, DevourQuality, StaticOperation};
impl CardPack {
    /// The counters for each devoured creature of each devour ability. `None`
    /// is the number of creatures that the ability devoured.
    pub(crate) fn devour_multipliers(
        &self,
        abilities: &[AbilityDefId],
    ) -> Vec<(Option<u32>, DevourQuality)> {
        abilities
            .iter()
            .filter_map(|id| {
                let ability = self.catalog.ability(*id)?;
                match self.replacement_operation(ability)? {
                    StaticOperation::Devour {
                        multiplier,
                        quality,
                    } => Some((Some(multiplier), quality)),
                    StaticOperation::DevourPerDevoured => Some((None, DevourQuality::Creature)),
                    _ => None,
                }
            })
            .collect()
    }
}
