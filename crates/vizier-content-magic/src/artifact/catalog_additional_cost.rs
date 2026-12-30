#![forbid(clippy::wildcard_enum_match_arm)]

#[path = "catalog_additional_cost_alternatives.rs"]
mod alternatives;
#[path = "catalog_additional_cost_payment.rs"]
pub(super) mod payment;
#[path = "catalog_additional_cost_threshold.rs"]
mod threshold;
use crate::artifact::codec::{Decoder, Encoder};

use super::values::{decode_target_predicate, encode_target_predicate};
use super::{AdditionalCostDefinition, ArtifactError, evidence_cost};

/// The tag of a cost that names the object which granted the ability.
fn granting_object_tag(cost: &AdditionalCostDefinition) -> u8 {
    if matches!(cost, AdditionalCostDefinition::SacrificeGrantingObject) {
        60
    } else if matches!(cost, AdditionalCostDefinition::UnattachGrantingObject) {
        61
    } else if matches!(cost, AdditionalCostDefinition::TapGrantingObject) {
        187
    } else {
        188
    }
}

pub(super) fn encode(
    encoder: &mut Encoder,
    cost: &AdditionalCostDefinition,
) -> Result<(), ArtifactError> {
    match cost {
        AdditionalCostDefinition::EachOtherPlayerGainsLife(amount) => {
            encoder.u8(86);
            encoder.u16(*amount);
            Ok(())
        }
        AdditionalCostDefinition::DiscardHand => {
            encoder.u8(48);
            Ok(())
        }
        AdditionalCostDefinition::PayPlayerCounters { counter, count } => {
            encoder.u8(47);
            encoder.u8(super::counter_kind_tag(*counter));
            encoder.u16(*count);
            Ok(())
        }
        AdditionalCostDefinition::CollectEvidence(value) => evidence_cost::encode(encoder, *value),
        AdditionalCostDefinition::PutSourceCounters { counter, count } => {
            encode_placement(encoder, *counter, *count);
            Ok(())
        }
        AdditionalCostDefinition::Flash(mana) => super::paid_flash::encode(encoder, mana),
        AdditionalCostDefinition::Waterbend(amount) => {
            threshold::encode(encoder, cost, *amount);
            Ok(())
        }
        AdditionalCostDefinition::ForecastReveal { creature_word } => {
            encoder.u8(34);
            encoder.bool(*creature_word);
            Ok(())
        }
        AdditionalCostDefinition::RemoveSourceCounters { counter, count } => {
            encode_source_counters(encoder, *counter, count)
        }
        AdditionalCostDefinition::RemoveCounters {
            predicate,
            counter,
            minimum,
        } => super::additional_cost_counters::encode_remove_counters(
            encoder, predicate, *counter, *minimum,
        ),
        AdditionalCostDefinition::ExileXCardsFromYourGraveyard => {
            encoder.u8(31);
            Ok(())
        }
        AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(power) => {
            encoder.u8(32);
            encoder.u16(*power);
            Ok(())
        }
        AdditionalCostDefinition::SacrificeAttachedCreature => {
            encoder.u8(40);
            Ok(())
        }
        AdditionalCostDefinition::SacrificePermanentOrPayMana { predicate, mana } => {
            encoder.u8(46);
            encode_target_predicate(encoder, predicate)?;
            super::encode_cost(encoder, mana)
        }
        AdditionalCostDefinition::SacrificePermanentOrPay { predicate, amount } => {
            encoder.u8(36);
            encode_target_predicate(encoder, predicate)?;
            encoder.u16(*amount);
            Ok(())
        }
        AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken => {
            encoder.u8(28);
            Ok(())
        }
        AdditionalCostDefinition::Alternatives {
            permanent,
            discard,
            otherwise,
        } => alternatives::encode(
            encoder,
            permanent.as_ref(),
            discard.as_ref(),
            otherwise.as_ref(),
        ),
        AdditionalCostDefinition::Behold {
            quality,
            or_pay,
            grants_flash,
            hand_only,
            exiled,
        } => encode_behold(
            encoder,
            *quality,
            or_pay.as_ref(),
            [*grants_flash, *hand_only, *exiled],
        ),
        AdditionalCostDefinition::Counted {
            each,
            amount,
            reduces,
        } => encode_counted(encoder, each, *amount, *reduces),
        AdditionalCostDefinition::CraftMaterials(recipe) => {
            encoder.u8(30);
            super::craft::encode(encoder, recipe)
        }
        AdditionalCostDefinition::BlightX => {
            encoder.u8(63);
            Ok(())
        }
        AdditionalCostDefinition::Blight(amount) => {
            encoder.u8(27);
            encoder.u16(*amount);
            Ok(())
        }
        AdditionalCostDefinition::ExertSource => {
            encoder.u8(21);
            Ok(())
        }
        AdditionalCostDefinition::ReturnUnblockedAttacker => {
            encoder.u8(26);
            Ok(())
        }
        AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker => {
            encoder.u8(22);
            Ok(())
        }
        AdditionalCostDefinition::TapAttachedPermanent => {
            encoder.u8(7);
            Ok(())
        }
        AdditionalCostDefinition::DiscardChosenCard => {
            encoder.u8(4);
            Ok(())
        }
        AdditionalCostDefinition::PutHandCardOnLibraryTop => {
            encoder.u8(75);
            Ok(())
        }
        AdditionalCostDefinition::DiscardPermanentsOfType {
            count,
            permanent_type,
        } => {
            encoder.u8(25);
            encoder.u16(*count);
            encoder.u8(permanent_type.runtime_bit());
            Ok(())
        }
        AdditionalCostDefinition::DiscardMatching { count, object } => {
            encoder.u8(51);
            encoder.u16(*count);
            super::values::encode_selection_predicate(encoder, object)
        }
        AdditionalCostDefinition::RemoveCountersExact {
            predicate,
            counter,
            count,
        } => {
            encoder.u8(52);
            encode_target_predicate(encoder, predicate)?;
            encoder.u8(super::counter_kind_tag(*counter));
            encoder.u16(*count);
            Ok(())
        }
        AdditionalCostDefinition::RemoveAnyCounters { predicate, count } => {
            encoder.u8(55);
            encode_target_predicate(encoder, predicate)?;
            encoder.u16(*count);
            Ok(())
        }
        AdditionalCostDefinition::DiscardXCards(permanent_type) => {
            encoder.u8(50);
            encoder.bool(permanent_type.is_some());
            if let Some(permanent_type) = permanent_type {
                encoder.u8(permanent_type.runtime_bit());
            }
            Ok(())
        }
        AdditionalCostDefinition::SacrificeTokenSubtype(subtype) => {
            encoder.u8(6);
            super::values::encode_id(encoder, *subtype);
            Ok(())
        }
        AdditionalCostDefinition::ExileCardsFromYourGraveyard {
            count,
            card_types,
            exclude_source,
        } => payment::exile(encoder, *count, card_types, *exclude_source),
        AdditionalCostDefinition::ExileCardsFromSingleGraveyard { count, card_types } => {
            encoder.u8(14);
            encoder.u16(*count);
            super::values::encode_ids(encoder, card_types)
        }
        AdditionalCostDefinition::MoveLibraryTop { count, destination } => {
            encoder.u8(56);
            encoder.u16(*count);
            encoder.u8(match destination {
                crate::LibraryTopDestination::Exile => 1,
                crate::LibraryTopDestination::Graveyard => 2,
            });
            Ok(())
        }
        AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { creature } => {
            encoder.u8(127);
            encoder.bool(*creature);
            Ok(())
        }
        AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard => {
            encoder.u8(58);
            Ok(())
        }
        cost @ (AdditionalCostDefinition::SacrificeGrantingObject
        | AdditionalCostDefinition::UnattachGrantingObject
        | AdditionalCostDefinition::TapGrantingObject
        | AdditionalCostDefinition::ExileGrantingObject) => {
            encoder.u8(granting_object_tag(cost));
            Ok(())
        }
        AdditionalCostDefinition::ExileTopCardOfYourGraveyard => {
            encoder.u8(42);
            Ok(())
        }
        AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
            count,
            color,
            exclude_source,
        } => {
            encoder.u8(196);
            encoder.u16(*count);
            encoder.u8(super::values::mana_color_tag(*color));
            encoder.bool(*exclude_source);
            Ok(())
        }
        AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(card_type) => {
            encoder.u8(147);
            super::values::encode_id(encoder, *card_type);
            Ok(())
        }
        AdditionalCostDefinition::GraveyardCardsToLibraryBottom { count, source } => {
            encoder.u8(167);
            encoder.u16(*count);
            encoder.u8(u8::from(*source));
            Ok(())
        }
        // A fixed life cost keeps its published bytes; any other expression,
        // such as a chosen X, carries the whole typed number under its own tag.
        AdditionalCostDefinition::GainLife { recipient, amount } => {
            payment::gain(encoder, recipient, amount)
        }
        AdditionalCostDefinition::PayLife(count) => payment::pay_life(encoder, count),
        AdditionalCostDefinition::DiscardCard { color, nonmatching } => {
            encoder.u8(9);
            encoder.u8(super::values::mana_color_tag(*color));
            encoder.bool(*nonmatching);
            Ok(())
        }
        AdditionalCostDefinition::SacrificePermanent(predicate) => {
            encoder.u8(1);
            encode_target_predicate(encoder, predicate)
        }
        AdditionalCostDefinition::SacrificePermanentWithManaValue {
            predicate,
            mana_value,
        } => {
            encoder.u8(18);
            encode_target_predicate(encoder, predicate)?;
            super::values::encode_number(encoder, mana_value, 0)
        }
        AdditionalCostDefinition::RevealCardsFromHand { card, count } => {
            encoder.u8(59);
            encoder.u8(card.tag());
            encoder.u16(*count);
            Ok(())
        }
        AdditionalCostDefinition::ExileCardFromHand {
            color: Some(color),
            mana_value_x: false,
            count: 1,
        } => {
            encoder.u8(20);
            encoder.u8(super::values::mana_color_tag(*color));
            Ok(())
        }
        // Any card, or a card with mana value X, states more than a color.
        AdditionalCostDefinition::ExileCardFromHand {
            color,
            mana_value_x,
            count: 1,
        } => {
            encoder.u8(65);
            encoder.bool(*mana_value_x);
            encoder.option(color.as_ref(), |encoder, color| {
                encoder.u8(super::values::mana_color_tag(*color));
                Ok(())
            })
        }
        // A catalog states one card; only an announced number states more.
        AdditionalCostDefinition::ExileCardFromHand { .. } => Err(ArtifactError::InvalidReference),
        AdditionalCostDefinition::ExilePermanent(predicate) => {
            encoder.u8(11);
            encode_target_predicate(encoder, predicate)
        }
        AdditionalCostDefinition::SacrificeAnotherPermanent(predicate) => {
            encoder.u8(12);
            encode_target_predicate(encoder, predicate)
        }
        AdditionalCostDefinition::SacrificePermanents { predicate, count } => {
            encoder.u8(13);
            encode_target_predicate(encoder, predicate)?;
            encoder.u16(*count);
            Ok(())
        }
        AdditionalCostDefinition::SacrificeAnyNumber(predicate) => {
            encoder.u8(16);
            encode_target_predicate(encoder, predicate)
        }
        AdditionalCostDefinition::ReturnPermanentsToHand { predicate, count } => {
            encoder.u8(17);
            encode_target_predicate(encoder, predicate)?;
            super::values::encode_number(encoder, count, 0)
        }

        AdditionalCostDefinition::TapPermanent(predicate) => {
            encoder.u8(8);
            encode_target_predicate(encoder, predicate)
        }
        AdditionalCostDefinition::TapPermanentCount { count, predicate } => {
            encoder.u8(15);
            encoder.u16(*count);
            encode_target_predicate(encoder, predicate)
        }
        AdditionalCostDefinition::UntapPermanentCount { count, predicate } => {
            encoder.u8(45);
            encoder.u16(*count);
            encode_target_predicate(encoder, predicate)
        }
        AdditionalCostDefinition::TapCreaturesTotalPower {
            minimum_power,
            exclude_source,
        } => {
            encoder.u8(if *exclude_source { 24 } else { 19 });
            encoder.u16(*minimum_power);
            Ok(())
        }
        AdditionalCostDefinition::DiscardLastCardDrawnThisTurn => {
            encoder.u8(2);
            Ok(())
        }
        AdditionalCostDefinition::DiscardRandomCards(count) => {
            encoder.u8(3);
            encoder.u16(*count);
            Ok(())
        }
    }
}

fn encode_counted(
    encoder: &mut Encoder,
    each: &AdditionalCostDefinition,
    amount: crate::CostAmount,
    reduces: u16,
) -> Result<(), ArtifactError> {
    encoder.u8(57);
    encoder.u16(reduces);
    encode_cost_amount(encoder, amount)?;
    encode(encoder, each)
}

fn encode_cost_amount(
    encoder: &mut Encoder,
    amount: crate::CostAmount,
) -> Result<(), ArtifactError> {
    match amount {
        crate::CostAmount::ChosenX => encoder.u8(1),
        crate::CostAmount::All => encoder.u8(2),
        crate::CostAmount::HalfLife => encoder.u8(4),
        crate::CostAmount::Optional => encoder.u8(5),
        crate::CostAmount::AnyNumberBesideX => encoder.u8(6),
        crate::CostAmount::Chosen { least, most } => {
            encoder.u8(3);
            encoder.u16(least);
            encoder.option(most.as_ref(), |encoder, most| {
                encoder.u16(*most);
                Ok(())
            })?;
        }
    }
    Ok(())
}

/// The bytes of a cost that shows one object. The two forms for a creature
/// have no other part.
fn encode_behold(
    encoder: &mut Encoder,
    quality: crate::BeholdQuality,
    or_pay: Option<&u16>,
    [grants_flash, hand_only, exiled]: [bool; 3],
) -> Result<(), ArtifactError> {
    let subtype = match quality {
        crate::BeholdQuality::Subtype(subtype) => subtype,
        crate::BeholdQuality::Creature => {
            encoder.u8(106);
            return Ok(());
        }
        crate::BeholdQuality::CreatureOrWarped => {
            encoder.u8(107);
            return Ok(());
        }
    };
    if exiled {
        encoder.u8(62);
        super::values::encode_id(encoder, subtype);
        return Ok(());
    }
    encoder.u8(if hand_only { 53 } else { 29 });
    super::values::encode_id(encoder, subtype);
    encoder.option(or_pay, |encoder, amount| {
        encoder.u16(*amount);
        Ok(())
    })?;
    encoder.bool(grants_flash);
    Ok(())
}

// Keep fixed life-cost bytes stable; expressions have their own existing tag.
pub(super) fn decode(decoder: &mut Decoder<'_>) -> Result<AdditionalCostDefinition, ArtifactError> {
    Ok(match decoder.u8()? {
        57 => {
            let reduces = decoder.u16()?;
            let amount = match decoder.u8()? {
                1 => crate::CostAmount::ChosenX,
                2 => crate::CostAmount::All,
                4 => crate::CostAmount::HalfLife,
                5 => crate::CostAmount::Optional,
                6 => crate::CostAmount::AnyNumberBesideX,
                3 => crate::CostAmount::Chosen {
                    least: decoder.u16()?,
                    most: decoder.option(Decoder::u16)?,
                },
                _ => return Err(ArtifactError::InvalidReference),
            };
            let each = decode(decoder)?;
            // A counted cost holds one plain part, so decoding ends.
            if matches!(each, AdditionalCostDefinition::Counted { .. }) {
                return Err(ArtifactError::InvalidReference);
            }
            AdditionalCostDefinition::Counted {
                each: Box::new(each),
                amount,
                reduces,
            }
        }
        39 => AdditionalCostDefinition::CollectEvidence(decoder.option(Decoder::u16)?.map_or(
            crate::EvidenceRequirement::TargetManaValue,
            crate::EvidenceRequirement::Fixed,
        )),
        33 => AdditionalCostDefinition::Waterbend(decoder.u16()?),
        47 => AdditionalCostDefinition::PayPlayerCounters {
            counter: super::decode_counter_kind(decoder.u8()?)?,
            count: decoder.u16()?,
        },
        44 => AdditionalCostDefinition::PutSourceCounters {
            counter: super::decode_counter_kind(decoder.u8()?)?,
            count: decoder.u16()?,
        },
        38 => AdditionalCostDefinition::Flash(super::decode_cost(decoder)?),
        40 => AdditionalCostDefinition::SacrificeAttachedCreature,
        31 => AdditionalCostDefinition::ExileXCardsFromYourGraveyard,
        tag @ (29 | 53) => AdditionalCostDefinition::Behold {
            quality: crate::BeholdQuality::Subtype(super::values::decode_id(decoder)?),
            or_pay: decoder.option(Decoder::u16)?,
            grants_flash: decoder.bool()?,
            hand_only: tag == 53,
            exiled: false,
        },
        62 => AdditionalCostDefinition::Behold {
            quality: crate::BeholdQuality::Subtype(super::values::decode_id(decoder)?),
            or_pay: None,
            grants_flash: false,
            hand_only: false,
            exiled: true,
        },
        54 => alternatives::decode(decoder)?,
        tag @ (106 | 107) => AdditionalCostDefinition::Behold {
            quality: if tag == 106 {
                crate::BeholdQuality::Creature
            } else {
                crate::BeholdQuality::CreatureOrWarped
            },
            or_pay: None,
            grants_flash: false,
            hand_only: false,
            exiled: false,
        },
        27 => AdditionalCostDefinition::Blight(decoder.u16()?),
        63 => AdditionalCostDefinition::BlightX,
        37 => AdditionalCostDefinition::RemoveSourceCounters {
            counter: super::decode_counter_kind(decoder.u8()?)?,
            count: super::values::decode_number(decoder, 0)?,
        },
        51 => AdditionalCostDefinition::DiscardMatching {
            count: decoder.u16()?,
            object: super::values::decode_selection_predicate(decoder)?,
        },
        52 => AdditionalCostDefinition::RemoveCountersExact {
            predicate: decode_target_predicate(decoder)?,
            counter: super::decode_counter_kind(decoder.u8()?)?,
            count: decoder.u16()?,
        },
        55 => AdditionalCostDefinition::RemoveAnyCounters {
            predicate: decode_target_predicate(decoder)?,
            count: decoder.u16()?,
        },
        35 => AdditionalCostDefinition::RemoveCounters {
            predicate: decode_target_predicate(decoder)?,
            counter: super::decode_counter_kind(decoder.u8()?)?,
            minimum: decoder.u16()?,
        },
        43 => AdditionalCostDefinition::ExileCardsFromYourGraveyard {
            count: decoder.u16()?,
            card_types: Vec::new(),
            exclude_source: false,
        },
        49 => AdditionalCostDefinition::ExileCardsFromYourGraveyard {
            count: decoder.u16()?,
            exclude_source: decoder.bool()?,
            card_types: super::values::decode_ids(decoder)?,
        },
        41 => AdditionalCostDefinition::GainLife {
            recipient: decode_target_predicate(decoder)?,
            amount: super::values::decode_number(decoder, 0)?,
        },
        23 => AdditionalCostDefinition::ExileCardsFromYourGraveyard {
            exclude_source: true,
            count: decoder.u16()?,
            card_types: Vec::new(),
        },
        21 => AdditionalCostDefinition::ExertSource,
        34 => AdditionalCostDefinition::ForecastReveal {
            creature_word: decoder.bool()?,
        },
        46 => AdditionalCostDefinition::SacrificePermanentOrPayMana {
            predicate: decode_target_predicate(decoder)?,
            mana: super::decode_cost(decoder)?,
        },
        36 => AdditionalCostDefinition::SacrificePermanentOrPay {
            predicate: decode_target_predicate(decoder)?,
            amount: decoder.u16()?,
        },
        22 => AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker,
        26 => AdditionalCostDefinition::ReturnUnblockedAttacker,
        7 => AdditionalCostDefinition::TapAttachedPermanent,
        48 => AdditionalCostDefinition::DiscardHand,
        86 => AdditionalCostDefinition::EachOtherPlayerGainsLife(decoder.u16()?),
        4 => AdditionalCostDefinition::DiscardChosenCard,
        75 => AdditionalCostDefinition::PutHandCardOnLibraryTop,
        25 => {
            let count = decoder.u16()?;
            let type_tag = decoder.u8()?;
            let permanent_type = crate::PermanentType::ALL
                .into_iter()
                .find(|permanent_type| permanent_type.runtime_bit() == type_tag)
                .ok_or(ArtifactError::InvalidReference)?;
            AdditionalCostDefinition::DiscardPermanentsOfType {
                count,
                permanent_type,
            }
        }
        50 => {
            let permanent_type = if decoder.bool()? {
                let type_tag = decoder.u8()?;
                Some(
                    crate::PermanentType::ALL
                        .into_iter()
                        .find(|permanent_type| permanent_type.runtime_bit() == type_tag)
                        .ok_or(ArtifactError::InvalidReference)?,
                )
            } else {
                None
            };
            AdditionalCostDefinition::DiscardXCards(permanent_type)
        }
        6 => AdditionalCostDefinition::SacrificeTokenSubtype(super::values::decode_id(decoder)?),
        14 => AdditionalCostDefinition::ExileCardsFromSingleGraveyard {
            count: decoder.u16()?,
            card_types: super::values::decode_ids(decoder)?,
        },
        42 => AdditionalCostDefinition::ExileTopCardOfYourGraveyard,
        196 => AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
            count: decoder.u16()?,
            color: super::values::decode_mana_color(decoder.u8()?)?,
            exclude_source: decoder.bool()?,
        },
        147 => AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(
            super::values::decode_id(decoder)?,
        ),
        167 => AdditionalCostDefinition::GraveyardCardsToLibraryBottom {
            count: decoder.u16()?,
            source: match decoder.u8()? {
                0 => false,
                1 => true,
                _ => return Err(ArtifactError::InvalidReference),
            },
        },
        60 => AdditionalCostDefinition::SacrificeGrantingObject,
        61 => AdditionalCostDefinition::UnattachGrantingObject,
        187 => AdditionalCostDefinition::TapGrantingObject,
        188 => AdditionalCostDefinition::ExileGrantingObject,
        58 => AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard,
        127 => AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard {
            creature: decoder.bool()?,
        },
        56 => AdditionalCostDefinition::MoveLibraryTop {
            count: decoder.u16()?,
            destination: match decoder.u8()? {
                1 => crate::LibraryTopDestination::Exile,
                2 => crate::LibraryTopDestination::Graveyard,
                _ => return Err(ArtifactError::InvalidReference),
            },
        },
        5 => AdditionalCostDefinition::PayLife(crate::NumberExpr::Constant(i64::from(
            decoder.u32()?,
        ))),
        10 => {
            let count = super::values::decode_number(decoder, 0)?;
            // Tag 5 is the only encoding of a fixed life cost.
            if matches!(count, crate::NumberExpr::Constant(value) if u32::try_from(value).is_ok()) {
                return Err(ArtifactError::InvalidReference);
            }
            AdditionalCostDefinition::PayLife(count)
        }
        9 => AdditionalCostDefinition::DiscardCard {
            color: super::values::decode_mana_color(decoder.u8()?)?,
            nonmatching: decoder.bool()?,
        },
        32 => AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(decoder.u16()?),
        28 => AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken,
        1 => AdditionalCostDefinition::SacrificePermanent(decode_target_predicate(decoder)?),
        18 => AdditionalCostDefinition::SacrificePermanentWithManaValue {
            predicate: decode_target_predicate(decoder)?,
            mana_value: super::values::decode_number(decoder, 0)?,
        },
        59 => AdditionalCostDefinition::RevealCardsFromHand {
            card: crate::RevealedCard::from_tag(decoder.u8()?)
                .ok_or(ArtifactError::InvalidReference)?,
            count: decoder.u16()?,
        },
        20 => AdditionalCostDefinition::ExileCardFromHand {
            color: Some(super::values::decode_mana_color(decoder.u8()?)?),
            mana_value_x: false,
            count: 1,
        },
        65 => AdditionalCostDefinition::ExileCardFromHand {
            mana_value_x: decoder.bool()?,
            color: decoder.option(|decoder| super::values::decode_mana_color(decoder.u8()?))?,
            count: 1,
        },
        30 => AdditionalCostDefinition::CraftMaterials(super::craft::decode(decoder)?),
        11 => AdditionalCostDefinition::ExilePermanent(decode_target_predicate(decoder)?),
        12 => {
            AdditionalCostDefinition::SacrificeAnotherPermanent(decode_target_predicate(decoder)?)
        }
        13 => AdditionalCostDefinition::SacrificePermanents {
            predicate: decode_target_predicate(decoder)?,
            count: decoder.u16()?,
        },
        16 => AdditionalCostDefinition::SacrificeAnyNumber(decode_target_predicate(decoder)?),
        17 => AdditionalCostDefinition::ReturnPermanentsToHand {
            predicate: decode_target_predicate(decoder)?,
            count: super::values::decode_number(decoder, 0)?,
        },
        8 => AdditionalCostDefinition::TapPermanent(decode_target_predicate(decoder)?),
        15 => AdditionalCostDefinition::TapPermanentCount {
            count: decoder.u16()?,
            predicate: decode_target_predicate(decoder)?,
        },
        45 => AdditionalCostDefinition::UntapPermanentCount {
            count: decoder.u16()?,
            predicate: decode_target_predicate(decoder)?,
        },
        19 => AdditionalCostDefinition::TapCreaturesTotalPower {
            minimum_power: decoder.u16()?,
            exclude_source: false,
        },
        24 => AdditionalCostDefinition::TapCreaturesTotalPower {
            minimum_power: decoder.u16()?,
            exclude_source: true,
        },
        2 => AdditionalCostDefinition::DiscardLastCardDrawnThisTurn,
        3 => AdditionalCostDefinition::DiscardRandomCards(decoder.u16()?),
        tag => return Err(super::unknown("additional cost", tag)),
    })
}

fn encode_placement(encoder: &mut Encoder, counter: crate::CounterKind, count: u16) {
    encoder.u8(44);
    encoder.u8(super::counter_kind_tag(counter));
    encoder.u16(count);
}

fn encode_source_counters(
    encoder: &mut Encoder,
    counter: crate::CounterKind,
    count: &crate::NumberExpr,
) -> Result<(), ArtifactError> {
    encoder.u8(37);
    encoder.u8(super::counter_kind_tag(counter));
    super::values::encode_number(encoder, count, 0)
}

#[cfg(test)]
mod colored_graveyard_tests {
    use super::*;

    #[test]
    fn colored_graveyard_wire_round_trip_and_refusals() {
        let colors = [
            (crate::ManaColor::White, 1),
            (crate::ManaColor::Blue, 2),
            (crate::ManaColor::Black, 3),
            (crate::ManaColor::Red, 4),
            (crate::ManaColor::Green, 5),
            (crate::ManaColor::Colorless, 6),
        ];
        for (color, tag) in colors {
            for exclude_source in [false, true] {
                let cost = AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
                    count: 0x1234,
                    color,
                    exclude_source,
                };
                let mut encoder = Encoder::default();
                encode(&mut encoder, &cost).unwrap();
                let bytes = encoder.finish();
                assert_eq!(bytes, [196, 0x34, 0x12, tag, u8::from(exclude_source)]);
                let mut decoder = Decoder::new(&bytes).unwrap();
                assert_eq!(decode(&mut decoder).unwrap(), cost);
                decoder.finish().unwrap();
                for end in 0..bytes.len() {
                    assert!(decode(&mut Decoder::new(&bytes[..end]).unwrap()).is_err());
                }
            }
        }
        assert!(decode(&mut Decoder::new(&[196, 3, 0, 255, 0]).unwrap()).is_err());
        assert!(decode(&mut Decoder::new(&[196, 3, 0, 3, 2]).unwrap()).is_err());
        assert!(decode(&mut Decoder::new(&[255]).unwrap()).is_err());
    }
}
