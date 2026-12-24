//! Resolve spending predicates once for both activation and resolution mana.
use std::collections::BTreeMap;

use crate::{
    CatalogError, ManaSpendAlternative, ManaSpendAtom, ManaSpendLiteral, ManaSpendQuality,
    ManaSpendQualitySpec, ManaSpendRestrictionDefinition as Definition,
    ManaSpendRestrictionSpec as Spec, SemanticRegistries,
};

pub(super) fn link(
    registries: &SemanticRegistries,
    restrictions: &[Spec],
) -> Result<Vec<Definition>, CatalogError> {
    let mut linked = Vec::new();
    let mut predicates = 0_usize;
    for restriction in restrictions {
        match restriction {
            Spec::NotForGenericCosts => linked.push(Definition::NotForGenericCosts),
            Spec::Predicate(predicate) => {
                // The groups of two predicates would join as alternatives.
                predicates += 1;
                if predicates > 1 {
                    return Err(CatalogError::InvalidReference);
                }
                link_predicate(registries, predicate, &mut linked)?;
            }
        }
    }
    linked.sort_unstable();
    linked.dedup();
    Ok(linked)
}

fn link_predicate(
    registries: &SemanticRegistries,
    predicate: &crate::ManaSpendPredicateSpec,
    linked: &mut Vec<Definition>,
) -> Result<(), CatalogError> {
    let mut groups = BTreeMap::<u8, ManaSpendAlternative<ManaSpendQuality>>::new();
    for term in predicate.terms.iter().flatten() {
        let atom = match term.atom {
            ManaSpendAtom::Quality(quality) => {
                ManaSpendAtom::Quality(link_quality(registries, quality)?)
            }
            ManaSpendAtom::Subject(fact) => ManaSpendAtom::Subject(fact),
        };
        let group = groups
            .entry(term.group)
            .or_insert_with(|| ManaSpendAlternative {
                payments: term.payments,
                literals: Vec::new(),
            });
        if term.negated || atom != ManaSpendAtom::Quality(ManaSpendQuality::Any) {
            group.literals.push(ManaSpendLiteral {
                atom,
                negated: term.negated,
            });
        }
    }
    // Identity order can differ from name order, so the groups are numbered
    // again by catalog identity.
    let terms = crate::mana_spend_terms(groups.into_values().collect(), ManaSpendQuality::Any)
        .ok_or(CatalogError::InvalidReference)?;
    linked.extend(terms.into_iter().map(Definition::Term));
    for rider in predicate.riders.iter().flatten() {
        let spell = rider
            .spell
            .map(|spell| {
                Ok::<_, CatalogError>(crate::ManaRiderSpell {
                    negated: spell.negated,
                    quality: link_quality(registries, spell.quality)?,
                    card_type: spell
                        .card_type
                        .map(|kind| super::registry_id(&registries.card_types, kind.oracle_name()))
                        .transpose()?,
                })
            })
            .transpose()?;
        linked.push(Definition::Rider(crate::ManaSpendRider {
            effect: rider.effect,
            spell,
        }));
    }
    Ok(())
}

fn link_quality(
    registries: &SemanticRegistries,
    quality: ManaSpendQualitySpec,
) -> Result<ManaSpendQuality, CatalogError> {
    let card_type = |kind: crate::RegionCardType| {
        super::registry_id(&registries.card_types, kind.oracle_name())
    };
    Ok(match quality {
        ManaSpendQualitySpec::Any => ManaSpendQuality::Any,
        ManaSpendQualitySpec::CardType(kind) => ManaSpendQuality::CardType(card_type(kind)?),
        ManaSpendQualitySpec::Subtype(name) => {
            ManaSpendQuality::Subtype(super::registry_id(&registries.subtypes, name)?)
        }
        ManaSpendQualitySpec::Supertype(kind) => ManaSpendQuality::Supertype(super::registry_id(
            &registries.supertypes,
            kind.oracle_name(),
        )?),
        ManaSpendQualitySpec::Color(color) => ManaSpendQuality::Color(color),
        ManaSpendQualitySpec::Colorless => ManaSpendQuality::Colorless,
        ManaSpendQualitySpec::Multicolored => ManaSpendQuality::Multicolored,
        ManaSpendQualitySpec::Fact(fact) => ManaSpendQuality::Fact(fact),
    })
}
