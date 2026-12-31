use super::CardPack;
use vizier_content_magic::CardDefId;

impl CardPack {
    pub(crate) fn has_cleanup_flash(
        &self,
        ability: &vizier_content_magic::AbilityDefinition,
    ) -> bool {
        self.ability_static_restrictions(ability).any(|(_, rule)| {
            *rule == vizier_content_magic::StaticRestriction::FlashWithCleanupSacrifice
        })
    }

    /// Flash on the card's front face permits casting at instant speed.
    #[inline]
    pub(crate) fn can_cast_at_instant_speed(&self, id: CardDefId) -> bool {
        if let Some(face_id) = self.catalog.card(id).and_then(|c| c.faces.first().copied())
            && let Some(info) = self.runtime_index.face_spell_info(face_id)
        {
            return info.can_cast_at_instant_speed;
        }
        self.is_instant(id)
            || self.has_keyword(id, "Flash")
            || self.iter_abilities(id).any(|a| self.has_cleanup_flash(a))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::CardPack;

    pub(crate) fn printed_flash_grants_instant_timing_to_any_card_type() {
        let cards = [
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000f001","name":"Generic Flash Creature","layout":"normal","type_line":"Creature — Cat","oracle_text":"Flash","power":"2","toughness":"2","keywords":["Flash"]}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000f002","name":"Generic Flash Artifact","layout":"normal","type_line":"Artifact","oracle_text":"Flash","keywords":["Flash"]}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000f003","name":"Generic Plain Creature","layout":"normal","type_line":"Creature — Cat","power":"2","toughness":"2"}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000f004","name":"Generic Instant","layout":"normal","type_line":"Instant","oracle_text":"Generic Instant deals 2 damage to any target."}"#,
        ];
        let pack = CardPack::from_json_lines(&cards.join("\n")).expect("flash catalog");
        for name in [
            "Generic Flash Creature",
            "Generic Flash Artifact",
            "Generic Instant",
        ] {
            let id = pack.id_for_name(name).expect("card ID");
            assert!(pack.can_cast_at_instant_speed(id), "{name}");
        }
        let plain = pack
            .id_for_name("Generic Plain Creature")
            .expect("plain ID");
        assert!(!pack.can_cast_at_instant_speed(plain));
    }
}
