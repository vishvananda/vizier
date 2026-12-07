use super::MagicEngine;
use vizier_core::ObjectId;

impl MagicEngine {
    pub(super) fn object_has_bands_with_other(&self, object: ObjectId) -> bool {
        self.object_has_keyword(object, "Bands with Other")
            || self.object_has_keyword(object, "Bands with Other Legendary Creatures")
    }

    pub(super) fn valid_bands_with_other(&self, members: &[ObjectId]) -> bool {
        let Some(first) = members.first() else {
            return false;
        };
        let Some(first_characteristics) = self.current_characteristics_shared(*first).ok() else {
            return false;
        };
        let Some(creature) = self.pack.catalog().registries.card_types.id_for("Creature") else {
            return false;
        };
        let named = members.iter().all(|member| {
            self.current_characteristics_shared(*member)
                .is_ok_and(|current| {
                    current.name == first_characteristics.name
                        && current.type_line.card_types.contains(&creature)
                        && current.controller == first_characteristics.controller
                })
        }) && members
            .iter()
            .any(|member| self.object_has_keyword(*member, "Bands with Other"));
        let legendary = self
            .pack
            .catalog()
            .registries
            .supertypes
            .id_for("Legendary");
        let legendary_band = legendary.is_some_and(|legendary| {
            members.iter().all(|member| {
                self.current_characteristics_shared(*member)
                    .is_ok_and(|current| {
                        current.type_line.card_types.contains(&creature)
                            && current.type_line.supertypes.contains(&legendary)
                            && current.controller == first_characteristics.controller
                    })
            })
        }) && members
            .iter()
            .any(|member| self.object_has_keyword(*member, "Bands with Other Legendary Creatures"));
        named || legendary_band
    }

    pub(super) fn bands_with_other_damage_authority(&self, members: &[ObjectId]) -> bool {
        // A qualifying pair gives authority over damage to the whole group,
        // even when other recipients do not share the pair's quality.
        members.iter().any(|first| {
            self.object_has_bands_with_other(*first)
                && members.iter().any(|second| {
                    first != second && self.valid_bands_with_other(&[*first, *second])
                })
        })
    }
}
