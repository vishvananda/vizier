//! Canonical decoding of the typed as-enters integer declaration.
use super::CardPack;
use vizier_content_magic::{AbilityDefId, StoredIntegerChoice};

impl CardPack {
    pub(crate) fn entry_integer_for_abilities(
        &self,
        abilities: &[AbilityDefId],
    ) -> Option<StoredIntegerChoice> {
        self.entry_integer_for_cast(abilities, false)
    }

    pub(crate) fn entry_integer_for_cast(
        &self,
        abilities: &[AbilityDefId],
        escaped: bool,
    ) -> Option<StoredIntegerChoice> {
        self.entry_integer_with_riot_for_cast(abilities, self.riot_instances(abilities), escaped)
    }

    pub(crate) fn entry_integer_with_riot(
        &self,
        abilities: &[AbilityDefId],
        riot_instances: u32,
    ) -> Option<StoredIntegerChoice> {
        self.entry_integer_with_riot_for_cast(abilities, riot_instances, false)
    }

    fn entry_integer_with_riot_for_cast(
        &self,
        abilities: &[AbilityDefId],
        riot_instances: u32,
        escaped: bool,
    ) -> Option<StoredIntegerChoice> {
        if crate::game::tribute::amount(self, abilities).is_some() {
            return Some(StoredIntegerChoice {
                slot: vizier_content_magic::tribute::PAID_SLOT,
                minimum: 0,
                maximum: 1,
                optional: false,
            });
        }
        if let Some(choice) =
            crate::game::entry_counter_choice::declaration_for_entry(self, abilities, escaped)
        {
            return Some(choice.declaration(riot_instances));
        }
        if riot_instances > 0 {
            return Some(vizier_content_magic::riot::choice(riot_instances));
        }
        let mut stored = abilities
            .iter()
            .filter(|id| !self.is_riot_ability(**id))
            .filter_map(|id| self.catalog().ability(*id))
            .filter_map(|ability| ability.programs.replacement)
            .filter_map(|id| self.catalog().program(id))
            .filter(|program| {
                matches!(
                    vizier_content_magic::entry_counter_choice::decode(program),
                    Ok(None)
                )
            })
            .filter_map(|program| {
                vizier_content_magic::decode_entry_stored_integer(program)
                    .ok()
                    .flatten()
            });
        let mut choice = stored.next()?;
        // Each instance of unleash may put its own counter (rules 113.2c and
        // 702.98a), so one answer counts the instances that are used.
        if choice.slot == vizier_content_magic::unleash::CHOICE_SLOT {
            let others = stored.filter(|other| other.slot == choice.slot).count();
            choice.maximum += i64::try_from(others).expect("bounded catalog abilities");
        }
        Some(choice)
    }
}
