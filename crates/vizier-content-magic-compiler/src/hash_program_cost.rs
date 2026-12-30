//! Magic's stable authoring-cost hash tags, including typed extension leaves.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::super::hash_mana_color;
use super::{
    CanonicalHasher, hash_len, hash_number, hash_permanent_types, hash_target_spec_predicate,
};
use crate::{AdditionalCostExtension as Extension, AdditionalCostSpec as Cost};
pub(in crate::hash) fn hash(hash: &mut CanonicalHasher, costs: &[Cost]) {
    hash_len(hash, costs.len());
    for cost in costs {
        match cost {
            Cost::Extension(Extension::DiscardHand) => hash.tag(48),
            Cost::Extension(Extension::EachOtherPlayerGainsLife(amount)) => {
                hash.tag(86);
                hash.u32(u32::from(*amount));
            }
            Cost::Extension(Extension::PayPlayerCounters { counter, count }) => {
                hash.tag(47);
                hash.i64(counter.runtime_tag());
                hash.u32(u32::from(*count));
            }
            Cost::Extension(Extension::CollectEvidence(requirement)) => {
                hash.tag(37);
                match requirement {
                    vizier_content_magic::EvidenceRequirement::Fixed(n) => {
                        hash.tag(0);
                        hash.u32(u32::from(*n));
                    }
                    vizier_content_magic::EvidenceRequirement::TargetManaValue => hash.tag(1),
                }
            }
            Cost::PutSourceCounters { counter, count } => {
                hash.bytes(b"put-source-counters-cost-v1");
                hash.i64(counter.runtime_tag());
                hash.u32(u32::from(*count));
            }
            Cost::Extension(Extension::Flash(mana)) => {
                hash.tag(36);
                crate::hash::hash_mana_cost(hash, mana);
            }
            crate::AdditionalCostSpec::Extension(crate::AdditionalCostExtension::Waterbend(
                amount,
            )) => {
                hash.tag(31);
                hash.u32(u32::from(*amount));
            }
            Cost::RemoveSourceCounters { counter, count } => {
                hash.tag(35);
                hash.i64(counter.runtime_tag());
                hash_number(hash, Some(count));
            }
            Cost::RemoveCounters {
                selection,
                counter,
                minimum,
            } => {
                hash.tag(33);
                hash_target_spec_predicate(hash, selection);
                hash.i64(counter.runtime_tag());
                hash.u32(u32::from(*minimum));
            }
            Cost::Extension(Extension::Behold {
                quality,
                or_pay,
                grants_flash,
                hand_only,
                exiled,
            }) => {
                if *exiled {
                    hash.tag(63);
                }
                // Absent for a behold, so its hash is unchanged.
                if *hand_only {
                    hash.tag(55);
                }
                match quality {
                    vizier_content_magic::BeholdQuality::Subtype(subtype) => {
                        hash.tag(29);
                        hash.bytes(subtype.as_bytes());
                    }
                    vizier_content_magic::BeholdQuality::Creature => hash.tag(106),
                    vizier_content_magic::BeholdQuality::CreatureOrWarped => hash.tag(107),
                }
                hash.bool(or_pay.is_some());
                if let Some(amount) = or_pay {
                    hash.u32(u32::from(*amount));
                }
                hash.bool(*grants_flash);
            }
            Cost::Extension(Extension::CraftMaterials(recipe)) => {
                hash.tag(30);
                vizier_content_magic::craft::hash_recipe(hash, recipe, |hash, subtype| {
                    hash.bytes(subtype.as_bytes());
                });
            }
            Cost::Extension(Extension::ForecastReveal { creature_word }) => {
                hash.tag(32);
                hash.bool(*creature_word);
            }
            Cost::Extension(Extension::RevealSourceReturnUnblockedAttacker) => hash.tag(20),
            Cost::Exhaust(predicate) => {
                hash.tag(8);
                hash_target_spec_predicate(hash, predicate);
            }
            Cost::Extension(Extension::TapPermanentCount { count, predicate }) => {
                hash.tag(13);
                hash.u32(u32::from(*count));
                hash_target_spec_predicate(hash, predicate);
            }
            Cost::Extension(Extension::UntapPermanentCount { count, predicate }) => {
                hash.tag(45);
                hash.u32(u32::from(*count));
                hash_target_spec_predicate(hash, predicate);
            }
            Cost::Extension(Extension::TapCreaturesTotalPower {
                minimum_power,
                exclude_source,
            }) => {
                hash.tag(if *exclude_source { 23 } else { 19 });
                hash.u32(u32::from(*minimum_power));
            }
            Cost::Sacrifice(predicate) => {
                hash.tag(1);
                hash_target_spec_predicate(hash, predicate);
            }
            Cost::Extension(Extension::SacrificePermanentWithManaValue {
                predicate,
                mana_value,
            }) => {
                hash.tag(18);
                hash_target_spec_predicate(hash, predicate);
                hash_number(hash, Some(mana_value));
            }
            Cost::Extension(Extension::SacrificePermanentOrPayMana { predicate, mana }) => {
                hash.bytes(b"sacrifice-permanent-or-pay-mana-v1");
                hash_target_spec_predicate(hash, predicate);
                crate::hash::hash_mana_cost(hash, mana);
            }
            Cost::Extension(Extension::SacrificePermanentOrPay { predicate, amount }) => {
                hash.tag(35);
                hash_target_spec_predicate(hash, predicate);
                hash.u32(u32::from(*amount));
            }
            Cost::Exile(predicate) => {
                hash.tag(11);
                hash_target_spec_predicate(hash, predicate);
            }
            Cost::Extension(Extension::SacrificeAnotherPermanent(predicate)) => {
                hash.tag(12);
                hash_target_spec_predicate(hash, predicate);
            }
            Cost::Extension(Extension::SacrificePermanents { predicate, count }) => {
                hash.tag(13);
                hash_target_spec_predicate(hash, predicate);
                hash.u32(u32::from(*count));
            }
            Cost::Extension(Extension::SacrificeAnyNumber(predicate)) => {
                hash.tag(16);
                hash_target_spec_predicate(hash, predicate);
            }
            Cost::Extension(Extension::SacrificeAttachedCreature) => hash.tag(38),
            Cost::Extension(Extension::ReturnPermanentsToHand { predicate, count }) => {
                hash.tag(17);
                hash_target_spec_predicate(hash, predicate);
                hash_number(hash, Some(count));
            }
            Cost::Extension(Extension::BlightX) => hash.tag(64),
            Cost::Extension(Extension::Blight(amount)) => {
                hash.tag(24);
                hash.u32(u32::from(*amount));
            }
            Cost::Extension(Extension::Counted {
                each,
                amount,
                reduces,
            }) => {
                hash.tag(62);
                hash.u32(u32::from(*reduces));
                match amount {
                    vizier_content_magic::CostAmount::ChosenX => hash.tag(1),
                    vizier_content_magic::CostAmount::All => hash.tag(2),
                    vizier_content_magic::CostAmount::HalfLife => hash.tag(4),
                    vizier_content_magic::CostAmount::Optional => hash.tag(5),
                    vizier_content_magic::CostAmount::AnyNumberBesideX => hash.tag(6),
                    vizier_content_magic::CostAmount::Chosen { least, most } => {
                        hash.tag(3);
                        hash.u32(u32::from(*least));
                        hash.bool(most.is_some());
                        hash.u32(u32::from(most.unwrap_or_default()));
                    }
                }
                self::hash(hash, std::slice::from_ref(each));
            }
            Cost::Extension(Extension::ExileXCardsFromYourGraveyard) => hash.tag(31),
            Cost::Extension(Extension::DiscardXCards(permanent_type)) => {
                hash.tag(51);
                hash.bool(permanent_type.is_some());
                if let Some(permanent_type) = permanent_type {
                    hash.bytes(permanent_type.oracle_name().as_bytes());
                }
            }
            Cost::Extension(Extension::DiscardMatching { count, object }) => {
                hash.tag(52);
                hash.u32(u32::from(*count));
                super::special::hash_selection_predicate(hash, object);
            }
            Cost::Extension(Extension::RemoveCountersExact {
                predicate,
                counter,
                count,
            }) => {
                hash.tag(53);
                hash_target_spec_predicate(hash, predicate);
                hash.i64(counter.runtime_tag());
                hash.u32(u32::from(*count));
            }
            Cost::Extension(Extension::MoveLibraryTop { count, destination }) => {
                hash.tag(57);
                hash.u32(u32::from(*count));
                hash.tag(match destination {
                    vizier_content_magic::LibraryTopDestination::Exile => 1,
                    vizier_content_magic::LibraryTopDestination::Graveyard => 2,
                });
            }
            Cost::Extension(Extension::RemoveAnyCounters { predicate, count }) => {
                hash.tag(56);
                hash_target_spec_predicate(hash, predicate);
                hash.u32(u32::from(*count));
            }
            Cost::Extension(Extension::Alternatives {
                permanent,
                discard,
                otherwise,
            }) => {
                hash.tag(54);
                hash_alternatives(
                    hash,
                    permanent.as_ref(),
                    discard.as_ref(),
                    otherwise.as_ref(),
                );
            }
            Cost::Extension(Extension::ExertSource) => hash.tag(21),
            Cost::Extension(Extension::TapAttachedPermanent) => hash.tag(7),
            Cost::Extension(Extension::DiscardChosenCard) => hash.tag(4),
            Cost::Extension(Extension::PutHandCardOnLibraryTop) => hash.tag(75),
            Cost::Extension(Extension::DiscardPermanentsOfType {
                count,
                permanent_type,
            }) => {
                hash.tag(23);
                hash.u32(u32::from(*count));
                hash_permanent_types(hash, &[*permanent_type]);
            }
            Cost::Extension(Extension::SacrificeTokenSubtype(subtype)) => {
                hash.tag(6);
                hash.bytes(subtype.as_bytes());
            }
            Cost::Extension(Extension::ExileCardsFromSingleGraveyard {
                count,
                permanent_types,
            }) => {
                hash.tag(13);
                hash.u32(u32::from(*count));
                hash_permanent_types(hash, permanent_types);
            }
            Cost::Extension(Extension::ExileTopCardOfYourGraveyard) => hash.tag(40),
            Cost::Extension(Extension::ExileTopTypedCardOfYourGraveyard(card_type)) => {
                hash.tag(147);
                hash.bytes(card_type.oracle_name().as_bytes());
            }
            Cost::Extension(Extension::ExileTopColoredCardsFromYourGraveyard {
                count,
                color,
                exclude_source,
            }) => {
                hash.tag(196);
                hash.u32(u32::from(*count));
                hash_mana_color(hash, *color);
                hash.bool(*exclude_source);
            }
            Cost::Extension(Extension::GraveyardCardsToLibraryBottom { count, source }) => {
                hash.tag(167);
                hash.u32(u32::from(*count));
                hash.bool(*source);
            }
            Cost::Extension(Extension::SacrificeGrantingObject) => hash.tag(60),
            Cost::Extension(Extension::UnattachGrantingObject) => hash.tag(61),
            Cost::Extension(Extension::TapGrantingObject) => hash.tag(187),
            Cost::Extension(Extension::ExileGrantingObject) => hash.tag(188),
            Cost::Extension(Extension::PutOpponentExiledCardIntoGraveyard) => hash.tag(58),
            Cost::Extension(Extension::PutExiledWithSourceIntoGraveyard { creature }) => {
                hash.tag(127);
                hash.tag(u8::from(*creature));
            }
            Cost::Extension(Extension::DiscardLastCardDrawnThisTurn) => hash.tag(2),
            Cost::Extension(Extension::DiscardRandomCards(count)) => {
                hash.tag(3);
                hash.u32(u32::from(*count));
            }
            Cost::GainLife { recipient, amount } => {
                hash.tag(41);
                hash_target_spec_predicate(hash, recipient);
                hash_number(hash, Some(amount));
            }
            Cost::Extension(Extension::ExileCardsFromYourGraveyard {
                count,
                card_types,
                exclude_source,
            }) => {
                // An untyped pool that admits the source keeps its hash.
                if card_types.is_empty() && !*exclude_source {
                    hash.tag(42);
                    hash.u32(u32::from(*count));
                } else {
                    hash.tag(49);
                    hash.u32(u32::from(*count));
                    hash.bool(*exclude_source);
                    hash.u32(u32::try_from(card_types.len()).expect("bounded card types"));
                    for card_type in card_types {
                        hash.bytes(card_type.oracle_name().as_bytes());
                    }
                }
            }
            Cost::PayLife(count) => {
                if let crate::NumberExpr::Constant(value) = count
                    && let Ok(value) = u32::try_from(*value)
                {
                    hash.tag(5);
                    hash.u32(value);
                } else {
                    hash.tag(10);
                    hash_number(hash, Some(count));
                }
            }
            Cost::Extension(Extension::RevealCardsFromHand { card, count }) => {
                hash.tag(59);
                hash.tag(card.tag());
                hash.u32(u32::from(*count));
            }
            Cost::Extension(Extension::ExileCardFromHand {
                color,
                mana_value_x,
            }) => {
                if let (Some(color), false) = (color, mana_value_x) {
                    hash.tag(50);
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
            Cost::Extension(Extension::DiscardCard { color, nonmatching }) => {
                hash.tag(9);
                hash_mana_color(hash, *color);
                hash.bool(*nonmatching);
            }
        }
    }
}

fn hash_alternatives(
    hash: &mut CanonicalHasher,
    permanent: Option<&crate::ability_spec::PermanentAlternativeSpec>,
    discard: Option<&crate::ability_spec::DiscardAlternativeSpec>,
    otherwise: Option<&crate::ability_spec::ObjectlessAlternativeSpec>,
) {
    use crate::ability_spec::{
        ObjectlessAlternativeSpec as Objectless, PermanentAlternativeSpec as Permanent,
    };
    match permanent {
        None => hash.tag(0),
        Some(Permanent::Sacrifice(predicate)) => {
            hash.tag(1);
            hash_target_spec_predicate(hash, predicate);
        }
        Some(Permanent::Tap(predicate)) => {
            hash.tag(2);
            hash_target_spec_predicate(hash, predicate);
        }
        Some(Permanent::Blight(amount)) => {
            hash.tag(3);
            hash.u32(u32::from(*amount));
        }
    }
    hash.bool(discard.is_some());
    if let Some(discard) = discard {
        hash.bool(discard.object.is_some());
        if let Some(object) = &discard.object {
            super::special::hash_selection_predicate(hash, object);
        }
    }
    match otherwise {
        None => hash.tag(0),
        Some(Objectless::Mana(mana)) => {
            hash.tag(1);
            crate::hash::hash_mana_cost(hash, mana);
        }
        Some(Objectless::Life(amount)) => {
            hash.tag(2);
            hash.u32(u32::from(*amount));
        }
    }
}
