//! Hash the characteristic bounds without affecting existing target hashes.
use super::{CanonicalHasher, TargetPredicate, ability_zone_tag, hash_len};
pub(super) fn hash(hash: &mut CanonicalHasher, predicate: &TargetPredicate) {
    match predicate {
        TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype { zone, subtypes } => {
            hash.tag(76);
            hash.tag(ability_zone_tag(*zone));
            hash_len(hash, subtypes.len());
            for subtype in subtypes {
                hash.u32(subtype.index());
            }
        }
        TargetPredicate::SourceControllerZoneCardsWithAnySubtype { zone, subtypes } => {
            hash.tag(83);
            hash.tag(ability_zone_tag(*zone));
            hash_len(hash, subtypes.len());
            for subtype in subtypes {
                hash.u32(subtype.index());
            }
        }
        TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue {
            zone,
            card_types,
            maximum_mana_value,
        } => {
            hash.tag(75);
            hash.tag(ability_zone_tag(*zone));
            hash_len(hash, card_types.len());
            for card_type in card_types {
                hash.u32(card_type.index());
            }
            hash.u32(*maximum_mana_value);
        }
        TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
            zone,
            card_types,
            required_subtypes,
            maximum_mana_value,
        } => {
            hash.tag(if card_types.is_empty() { 71 } else { 81 });
            hash.tag(ability_zone_tag(*zone));
            if !card_types.is_empty() {
                hash_len(hash, card_types.len());
                for card_type in card_types {
                    hash.u32(card_type.index());
                }
            }
            hash_len(hash, required_subtypes.len());
            for subtype in required_subtypes {
                hash.u32(subtype.index());
            }
            hash.u32(*maximum_mana_value);
        }
        _ => unreachable!("bounded zone-card predicate"),
    }
}
