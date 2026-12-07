use super::program::hash_number;
use super::{hash_len, hash_mana_color, hash_target_predicate};
use crate::NumberExpr;
use vizier_core::CanonicalHasher;

pub(super) fn hash(hash: &mut CanonicalHasher, costs: &[crate::AdditionalCostDefinition]) {
    hash_len(hash, costs.len());
    for cost in costs {
        match cost {
            crate::AdditionalCostDefinition::CollectEvidence(requirement) => {
                hash.tag(39);
                match requirement {
                    crate::EvidenceRequirement::Fixed(n) => {
                        hash.tag(0);
                        hash.u32(u32::from(*n));
                    }
                    crate::EvidenceRequirement::TargetManaValue => hash.tag(1),
                }
            }
            crate::AdditionalCostDefinition::PutSourceCounters { counter, count } => {
                hash.tag(44);
                hash.i64(counter.runtime_tag());
                hash.u32(u32::from(*count));
            }
            crate::AdditionalCostDefinition::Flash(mana) => {
                hash.tag(38);
                super::hash_mana_cost(hash, mana);
            }
            crate::AdditionalCostDefinition::RemoveSourceCounters { counter, count } => {
                hash.tag(37);
                hash.i64(counter.runtime_tag());
                hash_number(hash, Some(count));
            }
            crate::AdditionalCostDefinition::RemoveCounters {
                predicate,
                counter,
                minimum,
            } => {
                hash.tag(35);
                hash_target_predicate(hash, predicate);
                hash.i64(counter.runtime_tag());
                hash.u32(u32::from(*minimum));
            }
            crate::AdditionalCostDefinition::ExileXCardsFromYourGraveyard => hash.tag(31),
            crate::AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(power) => {
                hash.tag(32);
                hash.u32(u32::from(*power));
            }
            crate::AdditionalCostDefinition::SacrificeAttachedCreature => hash.tag(40),
            crate::AdditionalCostDefinition::Waterbend(amount) => {
                hash.tag(33);
                hash.u32(u32::from(*amount));
            }
            crate::AdditionalCostDefinition::SacrificePermanentOrPayMana { predicate, mana } => {
                hash.tag(46);
                hash_target_predicate(hash, predicate);
                super::hash_mana_cost(hash, mana);
            }
            crate::AdditionalCostDefinition::SacrificePermanentOrPay { predicate, amount } => {
                hash.tag(36);
                hash_target_predicate(hash, predicate);
                hash.u32(u32::from(*amount));
            }
            crate::AdditionalCostDefinition::Behold {
                subtype,
                or_pay,
                grants_flash,
            } => {
                hash.tag(29);
                hash.u32(subtype.index());
                hash.bool(or_pay.is_some());
                if let Some(amount) = or_pay {
                    hash.u32(u32::from(*amount));
                }
                hash.bool(*grants_flash);
            }
            crate::AdditionalCostDefinition::CraftMaterials(recipe) => {
                hash.tag(30);
                crate::craft::hash_recipe(hash, recipe, |hash, subtype| hash.u32(subtype.index()));
            }
            crate::AdditionalCostDefinition::ForecastReveal { creature_word } => {
                hash.tag(34);
                hash.bool(*creature_word);
            }
            crate::AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker => hash.tag(20),
            crate::AdditionalCostDefinition::ReturnUnblockedAttacker => hash.tag(26),
            crate::AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken => hash.tag(28),
            crate::AdditionalCostDefinition::SacrificePermanent(predicate) => {
                hash.tag(1);
                hash_target_predicate(hash, predicate);
            }
            crate::AdditionalCostDefinition::SacrificePermanentWithManaValue {
                predicate,
                mana_value,
            } => {
                hash.tag(18);
                hash_target_predicate(hash, predicate);
                hash_number(hash, Some(mana_value));
            }
            crate::AdditionalCostDefinition::ExilePermanent(predicate) => {
                hash.tag(11);
                hash_target_predicate(hash, predicate);
            }
            crate::AdditionalCostDefinition::SacrificeAnotherPermanent(predicate) => {
                hash.tag(12);
                hash_target_predicate(hash, predicate);
            }
            crate::AdditionalCostDefinition::SacrificePermanents { predicate, count } => {
                hash.tag(13);
                hash_target_predicate(hash, predicate);
                hash.u32(u32::from(*count));
            }
            crate::AdditionalCostDefinition::SacrificeAnyNumber(predicate) => {
                hash.tag(16);
                hash_target_predicate(hash, predicate);
            }
            crate::AdditionalCostDefinition::ReturnPermanentsToHand { predicate, count } => {
                hash.tag(17);
                hash_target_predicate(hash, predicate);
                hash_number(hash, Some(count));
            }
            crate::AdditionalCostDefinition::SacrificeTokenSubtype(subtype) => {
                hash.tag(6);
                hash.u32(subtype.index());
            }
            crate::AdditionalCostDefinition::ExileCardsFromYourGraveyard {
                count,
                exclude_source,
            } => {
                hash.tag(if *exclude_source { 23 } else { 43 });
                hash.u32(u32::from(*count));
            }
            crate::AdditionalCostDefinition::ExileCardsFromSingleGraveyard {
                count,
                card_types,
            } => {
                hash.tag(13);
                hash.u32(u32::from(*count));
                hash_len(hash, card_types.len());
                for card_type in card_types {
                    hash.u32(card_type.index());
                }
            }
            crate::AdditionalCostDefinition::ExileTopCardOfYourGraveyard => hash.tag(42),
            crate::AdditionalCostDefinition::Blight(amount) => {
                hash.tag(27);
                hash.u32(u32::from(*amount));
            }
            crate::AdditionalCostDefinition::ExertSource => hash.tag(21),
            crate::AdditionalCostDefinition::TapAttachedPermanent => hash.tag(7),
            crate::AdditionalCostDefinition::DiscardChosenCard => hash.tag(4),
            crate::AdditionalCostDefinition::DiscardPermanentsOfType {
                count,
                permanent_type,
            } => {
                hash.tag(25);
                hash.u32(u32::from(*count));
                hash.tag(permanent_type.runtime_bit());
            }
            crate::AdditionalCostDefinition::TapPermanent(predicate) => {
                hash.tag(8);
                hash_target_predicate(hash, predicate);
            }
            crate::AdditionalCostDefinition::TapPermanentCount { count, predicate } => {
                hash.tag(13);
                hash.u32(u32::from(*count));
                hash_target_predicate(hash, predicate);
            }
            crate::AdditionalCostDefinition::UntapPermanentCount { count, predicate } => {
                hash.tag(45);
                hash.u32(u32::from(*count));
                hash_target_predicate(hash, predicate);
            }
            crate::AdditionalCostDefinition::TapCreaturesTotalPower {
                minimum_power,
                exclude_source,
            } => {
                hash.tag(if *exclude_source { 24 } else { 19 });
                hash.u32(u32::from(*minimum_power));
            }
            crate::AdditionalCostDefinition::DiscardLastCardDrawnThisTurn => hash.tag(2),
            crate::AdditionalCostDefinition::DiscardRandomCards(count) => {
                hash.tag(3);
                hash.u32(u32::from(*count));
            }
            crate::AdditionalCostDefinition::GainLife { recipient, amount } => {
                hash.tag(41);
                hash_target_predicate(hash, recipient);
                hash_number(hash, Some(amount));
            }
            crate::AdditionalCostDefinition::PayLife(count) => {
                if let NumberExpr::Constant(value) = count
                    && let Ok(value) = u32::try_from(*value)
                {
                    hash.tag(5);
                    hash.u32(value);
                } else {
                    hash.tag(10);
                    hash_number(hash, Some(count));
                }
            }
            crate::AdditionalCostDefinition::ExileCardFromHand { color } => {
                hash.tag(20);
                hash_mana_color(hash, *color);
            }
            crate::AdditionalCostDefinition::DiscardCard { color, nonmatching } => {
                hash.tag(9);
                hash_mana_color(hash, *color);
                hash.bool(*nonmatching);
            }
        }
    }
}

#[cfg(test)]
#[test]
fn blight_has_a_distinct_semantic_identity_from_excluding_source_power_cost() {
    let costs = [
        crate::AdditionalCostDefinition::TapCreaturesTotalPower {
            minimum_power: 2,
            exclude_source: true,
        },
        crate::AdditionalCostDefinition::ReturnUnblockedAttacker,
        crate::AdditionalCostDefinition::Blight(2),
    ];
    let hashes: Vec<_> = costs
        .iter()
        .map(|cost| {
            let mut hasher = vizier_core::CanonicalHasher::new(b"integration.cost");
            hash(&mut hasher, std::slice::from_ref(cost));
            hasher.finish()
        })
        .collect();
    assert_ne!(
        hashes[0], hashes[2],
        "blight must not share the power cost's semantic identity"
    );
}
