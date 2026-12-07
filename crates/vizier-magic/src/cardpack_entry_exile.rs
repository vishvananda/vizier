use vizier_content_magic::{AbilityDefId, StaticOperation};

use super::CardPack;

impl CardPack {
    pub(crate) fn entry_exile_creature_cards(
        &self,
        abilities: &[AbilityDefId],
    ) -> Option<Vec<vizier_content_magic::CounterKind>> {
        abilities.iter().find_map(|ability_id| {
            let ability = self.catalog.ability(*ability_id)?;
            match self.replacement_operation(ability)? {
                StaticOperation::EntersExilesCreatureCardsWithVariableCounters { counters } => {
                    Some(counters)
                }
                _ => None,
            }
        })
    }
}
