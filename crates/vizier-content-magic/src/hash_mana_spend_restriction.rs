use vizier_core::CanonicalHasher;

use crate::{
    CardTypeId, ManaSpendAtom, ManaSpendFact, ManaSpendQuality, ManaSpendRestrictionDefinition,
};

// Tags 1 to 5 and 7 to 12 named older restriction forms and take no new
// meaning.
pub(super) fn hash(hash: &mut CanonicalHasher, restriction: ManaSpendRestrictionDefinition) {
    match restriction {
        ManaSpendRestrictionDefinition::NotForGenericCosts => hash.tag(6),
        ManaSpendRestrictionDefinition::ProducedBy(producer) => {
            hash.tag(15);
            hash.tag(match producer {
                crate::ManaProducer::BasicLand => 1,
                crate::ManaProducer::Creature => 2,
            });
        }
        ManaSpendRestrictionDefinition::Term(term) => {
            hash.tag(13);
            hash.tag(term.group);
            hash.tag(term.payments);
            hash.tag(u8::from(term.negated));
            match term.atom {
                ManaSpendAtom::Quality(quality) => {
                    hash.tag(1);
                    hash_quality(hash, quality);
                }
                ManaSpendAtom::Subject(fact) => {
                    hash.tag(2);
                    hash.tag(fact.tag());
                }
            }
        }
        ManaSpendRestrictionDefinition::Rider(rider) => {
            hash.tag(14);
            hash.tag(rider.effect.tag());
            match rider.spell {
                None => hash.tag(1),
                Some(spell) => {
                    hash.tag(2);
                    hash.tag(u8::from(spell.negated));
                    hash_quality(hash, spell.quality);
                    hash_card_type(hash, spell.card_type);
                }
            }
        }
    }
}

fn hash_quality(hash: &mut CanonicalHasher, quality: ManaSpendQuality) {
    match quality {
        ManaSpendQuality::Any => hash.tag(1),
        ManaSpendQuality::CardType(id) => {
            hash.tag(2);
            hash.u32(id.index());
        }
        ManaSpendQuality::Subtype(id) => {
            hash.tag(3);
            hash.u32(id.index());
        }
        ManaSpendQuality::Supertype(id) => {
            hash.tag(4);
            hash.u32(id.index());
        }
        ManaSpendQuality::Color(color) => {
            hash.tag(5);
            hash.tag(color.runtime_bit());
        }
        ManaSpendQuality::Colorless => hash.tag(6),
        ManaSpendQuality::Multicolored => hash.tag(7),
        ManaSpendQuality::Fact(fact) => {
            hash.tag(8);
            hash.tag(fact.tag());
            match fact {
                ManaSpendFact::ManaValueAtLeast(value) => hash.u32(u32::from(value)),
                ManaSpendFact::ExactColorCount(value) => hash.u32(u32::from(value)),
                ManaSpendFact::VariableCost
                | ManaSpendFact::NoAbilities
                | ManaSpendFact::Commander
                | ManaSpendFact::ChosenCreatureType => {}
            }
        }
    }
}

fn hash_card_type(hash: &mut CanonicalHasher, card_type: Option<CardTypeId>) {
    match card_type {
        None => hash.tag(1),
        Some(id) => {
            hash.tag(2);
            hash.u32(id.index());
        }
    }
}
