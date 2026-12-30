use super::program::hash_number;
use super::{hash_len, hash_mana_color, hash_target_predicate};
use crate::NumberExpr;
use vizier_core::CanonicalHasher;

pub(super) fn hash(hash: &mut CanonicalHasher, costs: &[crate::AdditionalCostDefinition]) {
    hash_len(hash, costs.len());
    for cost in costs {
        match cost {
            crate::AdditionalCostDefinition::Counted {
                each,
                amount,
                reduces,
            } => {
                hash.tag(57);
                hash.u32(u32::from(*reduces));
                hash_cost_amount(hash, *amount);
                self::hash(hash, std::slice::from_ref(each));
            }
            crate::AdditionalCostDefinition::DiscardHand => hash.tag(48),
            crate::AdditionalCostDefinition::EachOtherPlayerGainsLife(amount) => {
                hash.tag(86);
                hash.u32(u32::from(*amount));
            }
            crate::AdditionalCostDefinition::PayPlayerCounters { counter, count } => {
                hash.tag(47);
                hash.i64(counter.runtime_tag());
                hash.u32(u32::from(*count));
            }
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
            crate::AdditionalCostDefinition::DiscardXCards(permanent_type) => {
                hash.tag(50);
                hash.bool(permanent_type.is_some());
                if let Some(permanent_type) = permanent_type {
                    hash.bytes(permanent_type.oracle_name().as_bytes());
                }
            }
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
                quality,
                or_pay,
                grants_flash,
                hand_only,
                exiled,
            } => hash_behold(
                hash,
                *quality,
                or_pay.as_ref(),
                [*grants_flash, *hand_only, *exiled],
            ),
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
                card_types,
                exclude_source,
            } => {
                if card_types.is_empty() {
                    hash.tag(if *exclude_source { 23 } else { 43 });
                    hash.u32(u32::from(*count));
                } else {
                    hash.tag(49);
                    hash.u32(u32::from(*count));
                    hash.bool(*exclude_source);
                    hash_len(hash, card_types.len());
                    for card_type in card_types {
                        hash.u32(card_type.index());
                    }
                }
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
            crate::AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(card_type) => {
                hash.tag(147);
                hash.u32(card_type.index());
            }
            crate::AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
                count,
                color,
                exclude_source,
            } => {
                hash.tag(196);
                hash.u32(u32::from(*count));
                hash_mana_color(hash, *color);
                hash.bool(*exclude_source);
            }
            crate::AdditionalCostDefinition::GraveyardCardsToLibraryBottom { count, source } => {
                hash.tag(167);
                hash.u32(u32::from(*count));
                hash.bool(*source);
            }
            crate::AdditionalCostDefinition::SacrificeGrantingObject => hash.tag(60),
            crate::AdditionalCostDefinition::UnattachGrantingObject => hash.tag(61),
            crate::AdditionalCostDefinition::TapGrantingObject => hash.tag(187),
            crate::AdditionalCostDefinition::ExileGrantingObject => hash.tag(188),
            crate::AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard => hash.tag(58),
            crate::AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { creature } => {
                hash.tag(127);
                hash.tag(u8::from(*creature));
            }
            crate::AdditionalCostDefinition::MoveLibraryTop { count, destination } => {
                hash.tag(56);
                hash.u32(u32::from(*count));
                hash.tag(match destination {
                    crate::LibraryTopDestination::Exile => 1,
                    crate::LibraryTopDestination::Graveyard => 2,
                });
            }
            crate::AdditionalCostDefinition::BlightX => hash.tag(63),
            crate::AdditionalCostDefinition::Blight(amount) => {
                hash.tag(27);
                hash.u32(u32::from(*amount));
            }
            crate::AdditionalCostDefinition::ExertSource => hash.tag(21),
            crate::AdditionalCostDefinition::TapAttachedPermanent => hash.tag(7),
            crate::AdditionalCostDefinition::DiscardChosenCard => hash.tag(4),
            crate::AdditionalCostDefinition::PutHandCardOnLibraryTop => hash.tag(75),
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
            crate::AdditionalCostDefinition::DiscardMatching { count, object } => {
                hash.tag(51);
                hash.u32(u32::from(*count));
                super::hash_selection_predicate(hash, object);
            }
            crate::AdditionalCostDefinition::RemoveCountersExact {
                predicate,
                counter,
                count,
            } => {
                hash.tag(52);
                hash_target_predicate(hash, predicate);
                hash.i64(counter.runtime_tag());
                hash.u32(u32::from(*count));
            }
            crate::AdditionalCostDefinition::RemoveAnyCounters { predicate, count } => {
                hash.tag(55);
                hash_target_predicate(hash, predicate);
                hash.u32(u32::from(*count));
            }
            crate::AdditionalCostDefinition::Alternatives {
                permanent,
                discard,
                otherwise,
            } => {
                hash.tag(54);
                hash_alternatives(
                    hash,
                    permanent.as_ref(),
                    discard.as_ref(),
                    otherwise.as_ref(),
                );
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
            crate::AdditionalCostDefinition::RevealCardsFromHand { card, count } => {
                hash.tag(59);
                hash.tag(card.tag());
                hash.u32(u32::from(*count));
            }
            crate::AdditionalCostDefinition::ExileCardFromHand {
                color,
                mana_value_x,
                count,
            } => {
                // One card is the printed form and keeps its hash.
                if *count != 1 {
                    hash.tag(66);
                    hash.u32(u32::from(*count));
                }
                if let (Some(color), false) = (color, mana_value_x) {
                    hash.tag(20);
                    hash_mana_color(hash, *color);
                } else {
                    hash.tag(65);
                    hash.bool(*mana_value_x);
                    hash.bool(color.is_some());
                    if let Some(color) = color {
                        hash_mana_color(hash, *color);
                    }
                }
            }
            crate::AdditionalCostDefinition::DiscardCard { color, nonmatching } => {
                hash.tag(9);
                hash_mana_color(hash, *color);
                hash.bool(*nonmatching);
            }
        }
    }
}

fn hash_behold(
    hash: &mut CanonicalHasher,
    quality: crate::BeholdQuality,
    or_pay: Option<&u16>,
    [grants_flash, hand_only, exiled]: [bool; 3],
) {
    if exiled {
        hash.tag(62);
    }
    // Absent for a behold, so its hash is unchanged.
    if hand_only {
        hash.tag(53);
    }
    match quality {
        crate::BeholdQuality::Subtype(subtype) => {
            hash.tag(29);
            hash.u32(subtype.index());
        }
        crate::BeholdQuality::Creature => hash.tag(106),
        crate::BeholdQuality::CreatureOrWarped => hash.tag(107),
    }
    hash.bool(or_pay.is_some());
    if let Some(amount) = or_pay {
        hash.u32(u32::from(*amount));
    }
    hash.bool(grants_flash);
}

fn hash_cost_amount(hash: &mut CanonicalHasher, amount: crate::CostAmount) {
    match amount {
        crate::CostAmount::ChosenX => hash.tag(1),
        crate::CostAmount::All => hash.tag(2),
        crate::CostAmount::HalfLife => hash.tag(4),
        crate::CostAmount::Optional => hash.tag(5),
        crate::CostAmount::AnyNumberBesideX => hash.tag(6),
        crate::CostAmount::Chosen { least, most } => {
            hash.tag(3);
            hash.u32(u32::from(least));
            hash.bool(most.is_some());
            hash.u32(u32::from(most.unwrap_or_default()));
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

fn hash_alternatives(
    hash: &mut CanonicalHasher,
    permanent: Option<&crate::PermanentAlternative>,
    discard: Option<&crate::DiscardAlternative>,
    otherwise: Option<&crate::ObjectlessAlternative>,
) {
    match permanent {
        None => hash.tag(0),
        Some(crate::PermanentAlternative::Sacrifice(predicate)) => {
            hash.tag(1);
            hash_target_predicate(hash, predicate);
        }
        Some(crate::PermanentAlternative::Tap(predicate)) => {
            hash.tag(2);
            hash_target_predicate(hash, predicate);
        }
        Some(crate::PermanentAlternative::Blight(amount)) => {
            hash.tag(3);
            hash.u32(u32::from(*amount));
        }
    }
    hash.bool(discard.is_some());
    if let Some(discard) = discard {
        hash.bool(discard.object.is_some());
        if let Some(object) = &discard.object {
            super::hash_selection_predicate(hash, object);
        }
    }
    match otherwise {
        None => hash.tag(0),
        Some(crate::ObjectlessAlternative::Mana(mana)) => {
            hash.tag(1);
            super::hash_mana_cost(hash, mana);
        }
        Some(crate::ObjectlessAlternative::Life(amount)) => {
            hash.tag(2);
            hash.u32(u32::from(*amount));
        }
    }
}
