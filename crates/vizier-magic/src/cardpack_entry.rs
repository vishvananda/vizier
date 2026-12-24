use vizier_content_magic::CardDefId;

use super::cardpack::CardPack;

impl CardPack {
    #[must_use]
    pub fn entry_life_payment(
        &self,
        id: CardDefId,
    ) -> Option<(u16, Option<vizier_content_magic::CharacteristicCount>)> {
        self.entry_life_payment_for_abilities(self.iter_abilities(id).map(|ability| ability.id))
    }

    pub(crate) fn entry_life_payment_for_abilities(
        &self,
        abilities: impl IntoIterator<Item = vizier_content_magic::AbilityDefId>,
    ) -> Option<(u16, Option<vizier_content_magic::CharacteristicCount>)> {
        abilities.into_iter().find_map(|ability| {
            self.catalog()
                .ability(ability)?
                .programs
                .replacement
                .and_then(|program| self.catalog().program(program))
                .and_then(|program| vizier_content_magic::decode_entry_life_payment(program).ok())
                .flatten()
        })
    }
}
