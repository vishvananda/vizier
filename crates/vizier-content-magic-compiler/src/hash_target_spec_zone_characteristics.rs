//! Authoring hash of subtype and mana-value restrictions in a player's zone.
use super::{CanonicalHasher, TargetSpecPredicate, hash_option_ability_zone, hash_strings};
pub(super) fn hash(hash: &mut CanonicalHasher, predicate: &TargetSpecPredicate) {
    match predicate {
        TargetSpecPredicate::SourceControllerZoneCards { zone, card_types } => {
            hash.tag(11);
            hash_option_ability_zone(hash, Some(*zone));
            super::hash_permanent_types(hash, card_types);
        }
        TargetSpecPredicate::SourceControllerZoneCreatureCardsWithAnySubtype { zone, subtypes } => {
            hash.tag(82);
            hash_option_ability_zone(hash, Some(*zone));
            hash_strings(hash, subtypes);
        }
        TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype { zone, subtypes } => {
            hash.tag(86);
            hash_option_ability_zone(hash, Some(*zone));
            hash_strings(hash, subtypes);
        }
        TargetSpecPredicate::SourceControllerZoneCardsWithTypesAndManaValue {
            zone,
            card_types,
            maximum_mana_value,
        } => {
            hash.tag(81);
            hash_option_ability_zone(hash, Some(*zone));
            super::hash_permanent_types(hash, card_types);
            hash.u32(*maximum_mana_value);
        }
        TargetSpecPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
            zone,
            card_types,
            required_subtypes,
            maximum_mana_value,
        } => {
            match card_types {
                crate::BoundedZoneCardTypes::Any => hash.tag(80),
                crate::BoundedZoneCardTypes::Permanent => hash.tag(87),
                crate::BoundedZoneCardTypes::Specific(types) => {
                    hash.tag(85);
                    super::hash_permanent_types(hash, types);
                }
            }
            hash_option_ability_zone(hash, Some(*zone));
            hash_strings(hash, required_subtypes);
            hash.u32(*maximum_mana_value);
        }
        _ => unreachable!("bounded zone-card predicate"),
    }
}
