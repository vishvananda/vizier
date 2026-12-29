//! Shared operand encoding for activation, resolution and dynamic mana restrictions.
use vizier_core::CanonicalHasher;

pub(super) fn hash(
    hash: &mut CanonicalHasher,
    spend_restrictions: &[crate::ManaSpendRestrictionSpec],
) {
    // Tags 1 to 5 and 7 to 12 named older restriction forms and take no new
    // meaning.
    for restriction in spend_restrictions {
        match restriction {
            crate::ManaSpendRestrictionSpec::NotForGenericCosts => hash.tag(6),
            crate::ManaSpendRestrictionSpec::Predicate(predicate) => {
                hash.tag(13);
                hash_predicate(hash, predicate);
            }
        }
    }
}

fn hash_predicate(hash: &mut CanonicalHasher, predicate: &crate::ManaSpendPredicateSpec) {
    super::hash_len(hash, predicate.terms.iter().flatten().count());
    for term in predicate.terms.iter().flatten() {
        hash.tag(term.group);
        hash.tag(term.payments);
        hash.tag(u8::from(term.negated));
        match term.atom {
            crate::ManaSpendAtom::Quality(quality) => {
                hash.tag(1);
                hash_quality(hash, quality);
            }
            crate::ManaSpendAtom::Subject(fact) => {
                hash.tag(2);
                hash.tag(fact.tag());
            }
        }
    }
    super::hash_len(hash, predicate.riders.iter().flatten().count());
    for rider in predicate.riders.iter().flatten() {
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

fn hash_quality(hash: &mut CanonicalHasher, quality: crate::ManaSpendQualitySpec) {
    use crate::{ManaSpendFact as Fact, ManaSpendQualitySpec as Quality};
    match quality {
        Quality::Any => hash.tag(1),
        Quality::CardType(kind) => {
            hash.tag(2);
            hash.tag(kind.runtime_bit());
        }
        Quality::Subtype(name) => {
            hash.tag(3);
            super::hash_len(hash, name.len());
            for byte in name.bytes() {
                hash.tag(byte);
            }
        }
        Quality::Supertype(kind) => {
            hash.tag(4);
            hash.u32(u32::try_from(kind.runtime_tag()).expect("bounded supertype tag"));
        }
        Quality::Color(color) => {
            hash.tag(5);
            hash.tag(color.runtime_bit());
        }
        Quality::Colorless => hash.tag(6),
        Quality::Multicolored => hash.tag(7),
        Quality::Fact(fact) => {
            hash.tag(8);
            hash.tag(fact.tag());
            match fact {
                Fact::ManaValueAtLeast(value) => hash.u32(u32::from(value)),
                Fact::ExactColorCount(value) => hash.u32(u32::from(value)),
                Fact::VariableCost
                | Fact::NoAbilities
                | Fact::Commander
                | Fact::ChosenCreatureType => {}
            }
        }
    }
}

fn hash_card_type(hash: &mut CanonicalHasher, card_type: Option<crate::RegionCardType>) {
    match card_type {
        None => hash.tag(1),
        Some(kind) => {
            hash.tag(2);
            hash.tag(kind.runtime_bit());
        }
    }
}
