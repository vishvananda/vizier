//! Canonical decoding of the typed as-enters integer declaration.
use super::CardPack;
use vizier_content_magic::{AbilityDefId, StoredIntegerChoice};

impl CardPack {
    pub(crate) fn entry_integer_for_abilities(
        &self,
        abilities: &[AbilityDefId],
    ) -> Option<StoredIntegerChoice> {
        self.entry_integer_with_riot(abilities, self.riot_instances(abilities))
    }

    pub(crate) fn entry_integer_with_riot(
        &self,
        abilities: &[AbilityDefId],
        riot_instances: u32,
    ) -> Option<StoredIntegerChoice> {
        if crate::game::tribute::amount(self, abilities).is_some() {
            return Some(StoredIntegerChoice {
                slot: vizier_content_magic::tribute::PAID_SLOT,
                minimum: 0,
                maximum: 1,
                optional: false,
            });
        }
        if let Some(choice) = crate::game::entry_counter_choice::declaration(self, abilities) {
            return Some(choice.declaration(riot_instances));
        }
        if riot_instances > 0 {
            return Some(vizier_content_magic::riot::choice(riot_instances));
        }
        abilities
            .iter()
            .filter(|id| !self.is_riot_ability(**id))
            .filter_map(|id| self.catalog().ability(*id))
            .filter_map(|ability| ability.programs.replacement)
            .filter_map(|id| self.catalog().program(id))
            .find_map(|program| {
                vizier_content_magic::decode_entry_stored_integer(program)
                    .ok()
                    .flatten()
            })
    }
}
