//! All printed instances take part in the entry replacement.
use super::CardPack;
use vizier_content_magic::{AbilityDefId, StaticOperation};
impl CardPack {
    pub(crate) fn is_riot_ability(&self, id: AbilityDefId) -> bool {
        self.catalog().ability(id).is_some_and(|ability| {
            self.replacement_operation(ability) == Some(StaticOperation::Riot)
        })
    }

    pub(crate) fn riot_instances(&self, abilities: &[AbilityDefId]) -> u32 {
        u32::try_from(
            abilities
                .iter()
                .filter(|id| self.is_riot_ability(**id))
                .count(),
        )
        .expect("bounded catalog abilities")
    }
}
