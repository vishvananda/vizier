//! Bounded codec for an object predicate.

#![forbid(clippy::wildcard_enum_match_arm)]

use crate::program_tags::unknown;
use crate::{CodecError, Decoder, Encoder};
use vizier_rules::{
    CastZone, CastZoneOwner, MAXIMUM_PREDICATE_DEPTH, MAXIMUM_PREDICATE_NODES, ObjectMeasure,
    ObjectPredicate, ObjectQuality, SHARED_CARD_TYPE_AMONG_TAG, SharedQuality, SharedWith,
    TargetedPlayers,
};

fn encode_shared_quality<E: From<CodecError>>(encoder: &mut Encoder<E>, quality: SharedQuality) {
    match quality {
        SharedQuality::Of(quality) => encoder.u8(ObjectMeasure::Quality(quality).tag()),
        SharedQuality::CardTypeAmong(mask) => {
            encoder.u8(SHARED_CARD_TYPE_AMONG_TAG);
            encoder.u8(mask);
        }
    }
}

/// Writes a predicate, parents before children.
///
/// # Errors
/// [`CodecError::Capacity`] for a list whose length does not fit.
pub fn encode_predicate<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    predicate: &ObjectPredicate,
) -> Result<(), E> {
    match predicate {
        ObjectPredicate::All(members) | ObjectPredicate::Any(members) => {
            encoder.u8(if matches!(predicate, ObjectPredicate::All(_)) {
                1
            } else {
                2
            });
            encoder.len(members.len())?;
            for member in members {
                encode_predicate(encoder, member)?;
            }
        }
        ObjectPredicate::Not(member) => {
            encoder.u8(3);
            encode_predicate(encoder, member)?;
        }
        ObjectPredicate::CardTypes(mask) => {
            encoder.u8(4);
            encoder.u8(*mask);
        }
        ObjectPredicate::Supertype(tag) => {
            encoder.u8(5);
            encoder.i64(*tag);
        }
        ObjectPredicate::Subtype(input) => {
            encoder.u8(6);
            encoder.u16(*input);
        }
        ObjectPredicate::Colors(mask) => {
            encoder.u8(7);
            encoder.u8(*mask);
        }
        ObjectPredicate::Keyword(tag) => {
            encoder.u8(8);
            encoder.i64(*tag);
        }
        ObjectPredicate::ControlledBy(input) => {
            encoder.u8(9);
            encoder.u16(*input);
        }
        ObjectPredicate::ControlledByOpponentOf(input) => {
            encoder.u8(10);
            encoder.u16(*input);
        }
        ObjectPredicate::OwnedBy(input) => {
            encoder.u8(11);
            encoder.u16(*input);
        }
        ObjectPredicate::OwnedByOpponentOf(input) => {
            encoder.u8(45);
            encoder.u16(*input);
        }
        ObjectPredicate::SameObject(input) => {
            encoder.u8(18);
            encoder.u16(*input);
        }
        ObjectPredicate::Token => encoder.u8(12),
        ObjectPredicate::Tapped => encoder.u8(13),
        ObjectPredicate::Attacking => encoder.u8(14),
        ObjectPredicate::Blocking => encoder.u8(15),
        ObjectPredicate::CardName(name) => {
            encoder.u8(20);
            encoder.hash(**name);
        }
        ObjectPredicate::ControlledByMonarch => encoder.u8(63),
        ObjectPredicate::CountsAsNamed(name) => {
            encoder.u8(62);
            encoder.hash(**name);
        }
        ObjectPredicate::Colorless => encoder.u8(16),
        ObjectPredicate::Modified => encoder.u8(22),
        ObjectPredicate::State(fact) => {
            encoder.u8(23);
            encoder.u8(fact.tag());
        }
        ObjectPredicate::ChosenBySource { kind, source } => {
            encoder.u8(25);
            encoder.u8(kind.tag());
            encoder.u16(*source);
        }
        ObjectPredicate::HasColorInput(input) => {
            encoder.u8(26);
            encoder.u16(*input);
        }
        ObjectPredicate::CardProperty(property) => {
            encoder.u8(50);
            encoder.i64(property.runtime_tag());
        }
        ObjectPredicate::HasCardNameInput(input) => {
            encoder.u8(51);
            encoder.u16(*input);
        }
        ObjectPredicate::HasCardTypeInput(input) => {
            encoder.u8(90);
            encoder.u16(*input);
        }
        ObjectPredicate::AttachedTo(host) => {
            encoder.u8(27);
            encode_predicate(encoder, host)?;
        }
        // The name of one object keeps its own short encoding.
        ObjectPredicate::Shares {
            quality: SharedQuality::Of(ObjectQuality::Name),
            with: SharedWith::Object,
            input,
        } => {
            encoder.u8(28);
            encoder.u16(*input);
        }
        ObjectPredicate::Shares {
            quality,
            with,
            input,
        } => {
            encoder.u8(29);
            encode_shared_quality(encoder, *quality);
            encoder.u8(with.tag());
            encoder.u16(*input);
        }
        ObjectPredicate::KeywordFamily(family) => {
            encoder.u8(30);
            encoder.u8(family.tag());
        }
        ObjectPredicate::AttackingPlayer { defender, input } => {
            encoder.u8(31);
            encoder.u8(defender.tag());
            encoder.u16(*input);
        }
        ObjectPredicate::BlockRelation { role, input } => {
            encoder.u8(32);
            encoder.u8(role.tag());
            encoder.u16(*input);
        }
        ObjectPredicate::InSet { input } => {
            encoder.u8(33);
            encoder.u16(*input);
        }
        ObjectPredicate::AttachedToPlayer { input } => {
            encoder.u8(34);
            encoder.u16(*input);
        }
        ObjectPredicate::HasAttached(test) => {
            encoder.u8(35);
            encode_predicate(encoder, test)?;
        }
        ObjectPredicate::PairedWith(member) => {
            encoder.u8(58);
            encode_predicate(encoder, member)?;
        }
        ObjectPredicate::ActedWith { act, role, partner } => {
            encoder.u8(59);
            encoder.u8(act.tag());
            encoder.u8(role.tag());
            encode_predicate(encoder, partner)?;
        }
        ObjectPredicate::SharesWithExiled { quality, input } => {
            encoder.u8(60);
            encode_shared_quality(encoder, *quality);
            encoder.u16(*input);
        }
        ObjectPredicate::SharesWithPresent {
            quality,
            with,
            set,
            member,
        } => {
            encoder.u8(180);
            encode_shared_quality(encoder, *quality);
            encoder.u8(with.tag());
            encoder.u8(set.tag());
            encode_predicate(encoder, member)?;
        }
        ObjectPredicate::ExtremeAmongPresent {
            number,
            highest,
            member,
        } => {
            encoder.u8(181);
            encoder.u8(number.tag());
            encoder.u8(u8::from(*highest));
            encode_predicate(encoder, member)?;
        }
        ObjectPredicate::InBlockWith { role, member } => {
            encoder.u8(57);
            encoder.u8(role.tag());
            encode_predicate(encoder, member)?;
        }
        ObjectPredicate::ManaSpentFrom { activation, source } => {
            encoder.u8(49);
            encoder.u8(u8::from(*activation));
            encode_predicate(encoder, source)?;
        }
        ObjectPredicate::ConvokedSource(input) => {
            encoder.u8(110);
            encoder.u16(*input);
        }
        ObjectPredicate::DamagedThisTurnBy(input) => {
            encoder.u8(43);
            encoder.u16(*input);
        }
        ObjectPredicate::NonManaActivatedAbility => encoder.u8(48),
        ObjectPredicate::HasBasicLandType => encoder.u8(56),
        ObjectPredicate::CountersPut { by, kind } => {
            encoder.u8(201);
            encoder.u8(u8::from(by.is_some()));
            if let Some(by) = by {
                encoder.u16(*by);
            }
            encoder.u8(kind.map_or(0, vizier_rules::CounterKind::tag));
        }
        ObjectPredicate::DamagedPlayerThisTurn(input) => {
            encoder.u8(44);
            encoder.u16(*input);
        }
        ObjectPredicate::TargetsPermanent(test) => {
            encoder.u8(40);
            encode_predicate(encoder, test)?;
        }
        ObjectPredicate::TargetsPlayer(players) => {
            encoder.u8(41);
            encoder.u8(players.tag());
            if let Some(input) = players.input() {
                encoder.u16(input);
            }
        }
        ObjectPredicate::OnStack(fact) => {
            encoder.u8(46);
            encoder.u8(fact.tag());
        }
        ObjectPredicate::AbilityOf(source) => {
            encoder.u8(47);
            encode_predicate(encoder, source)?;
        }
        ObjectPredicate::CastFrom { zone, owner, by } => {
            encoder.u8(42);
            encoder.u8(zone.tag());
            encoder.u8(owner.tag());
            if let CastZoneOwner::Player(input) = owner {
                encoder.u16(*input);
            }
            encoder.bool(by.is_some());
            if let Some(input) = by {
                encoder.u16(*input);
            }
        }
        ObjectPredicate::HasCounter => encoder.u8(21),
        ObjectPredicate::CounterCount {
            kind,
            comparison,
            value,
        } => {
            encoder.u8(19);
            // No counter kind has the tag zero, which states every kind.
            encoder.u8(kind.map_or(0, vizier_rules::CounterKind::tag));
            encoder.u8(comparison.tag());
            encoder.i64(*value);
        }
        ObjectPredicate::Compare {
            number,
            comparison,
            value,
        } => {
            encoder.u8(17);
            encoder.u8(number.tag());
            encoder.u8(comparison.tag());
            encoder.i64(*value);
        }
        ObjectPredicate::ParityInput { number, input } => {
            encoder.u8(61);
            encoder.u8(number.tag());
            encoder.u16(*input);
        }
        ObjectPredicate::CompareInput {
            number,
            comparison,
            input,
        } => {
            encoder.u8(24);
            encoder.u8(number.tag());
            encoder.u8(comparison.tag());
            encoder.u16(*input);
        }
    }
    Ok(())
}

/// Reads a predicate of at most [`MAXIMUM_PREDICATE_NODES`] nodes and
/// [`MAXIMUM_PREDICATE_DEPTH`] levels of connectives.
///
/// # Errors
/// [`CodecError::UnknownTag`], [`CodecError::LimitExceeded`] or a read error.
pub fn decode_predicate<E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<ObjectPredicate, E> {
    let mut nodes = 0;
    decode_node(decoder, 0, &mut nodes)
}

fn decode_node<E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
    depth: usize,
    nodes: &mut usize,
) -> Result<ObjectPredicate, E> {
    *nodes += 1;
    if *nodes > MAXIMUM_PREDICATE_NODES || depth > MAXIMUM_PREDICATE_DEPTH {
        return Err(CodecError::LimitExceeded.into());
    }
    let tag = decoder.u8()?;
    Ok(match tag {
        1 | 2 => {
            let length = decoder.length(MAXIMUM_PREDICATE_NODES)?;
            let mut members = Vec::new();
            for _ in 0..length {
                members.push(decode_node(decoder, depth + 1, nodes)?);
            }
            if tag == 1 {
                ObjectPredicate::All(members)
            } else {
                ObjectPredicate::Any(members)
            }
        }
        3 => ObjectPredicate::Not(Box::new(decode_node(decoder, depth + 1, nodes)?)),
        4 => ObjectPredicate::CardTypes(decoder.u8()?),
        5 => ObjectPredicate::Supertype(decoder.i64()?),
        6 => ObjectPredicate::Subtype(decoder.u16()?),
        7 => ObjectPredicate::Colors(decoder.u8()?),
        8 => ObjectPredicate::Keyword(decoder.i64()?),
        9 => ObjectPredicate::ControlledBy(decoder.u16()?),
        10 => ObjectPredicate::ControlledByOpponentOf(decoder.u16()?),
        11 => ObjectPredicate::OwnedBy(decoder.u16()?),
        12 => ObjectPredicate::Token,
        21 => ObjectPredicate::HasCounter,
        22 => ObjectPredicate::Modified,
        23 => {
            let tag = decoder.u8()?;
            ObjectPredicate::State(
                vizier_rules::ObjectStateFact::from_tag(tag)
                    .ok_or_else(|| unknown::<E>("object_state", tag))?,
            )
        }
        13 => ObjectPredicate::Tapped,
        14 => ObjectPredicate::Attacking,
        15 => ObjectPredicate::Blocking,
        20 => ObjectPredicate::CardName(Box::new(decoder.hash()?)),
        62 => ObjectPredicate::CountsAsNamed(Box::new(decoder.hash()?)),
        63 => ObjectPredicate::ControlledByMonarch,
        16 => ObjectPredicate::Colorless,
        17 => {
            let tag = decoder.u8()?;
            let number = vizier_rules::ObjectNumber::from_tag(tag)
                .ok_or_else(|| unknown::<E>("object_number", tag))?;
            let tag = decoder.u8()?;
            let comparison = vizier_rules::IntegerComparison::from_tag(tag)
                .ok_or_else(|| unknown::<E>("integer_comparison", tag))?;
            ObjectPredicate::Compare {
                number,
                comparison,
                value: decoder.i64()?,
            }
        }
        18 => ObjectPredicate::SameObject(decoder.u16()?),
        25 => {
            let tag = decoder.u8()?;
            let kind = vizier_rules::EntryValueKind::from_tag(tag)
                .filter(|kind| kind.is_object_quality())
                .ok_or_else(|| unknown::<E>("chosen_value_kind", tag))?;
            ObjectPredicate::ChosenBySource {
                kind,
                source: decoder.u16()?,
            }
        }
        26 => ObjectPredicate::HasColorInput(decoder.u16()?),
        50 => {
            let tag = decoder.i64()?;
            ObjectPredicate::CardProperty(
                vizier_rules::CardProperty::from_runtime_tag(tag).ok_or_else(|| {
                    unknown::<E>("card_property", u8::try_from(tag).unwrap_or(u8::MAX))
                })?,
            )
        }
        51 => ObjectPredicate::HasCardNameInput(decoder.u16()?),
        90 => ObjectPredicate::HasCardTypeInput(decoder.u16()?),
        27 => ObjectPredicate::AttachedTo(Box::new(decode_node(decoder, depth + 1, nodes)?)),
        28 => ObjectPredicate::Shares {
            quality: SharedQuality::Of(ObjectQuality::Name),
            with: SharedWith::Object,
            input: decoder.u16()?,
        },
        29 => decode_shares(decoder)?,
        30 => {
            let tag = decoder.u8()?;
            ObjectPredicate::KeywordFamily(
                vizier_rules::KeywordFamilyFact::from_tag(tag)
                    .ok_or_else(|| unknown::<E>("keyword_family", tag))?,
            )
        }
        31 => {
            let tag = decoder.u8()?;
            let defender = vizier_rules::AttackedKind::from_tag(tag)
                .ok_or_else(|| unknown::<E>("attacked_kind", tag))?;
            ObjectPredicate::AttackingPlayer {
                defender,
                input: decoder.u16()?,
            }
        }
        32 => {
            let tag = decoder.u8()?;
            let role = vizier_rules::BlockRole::from_tag(tag)
                .ok_or_else(|| unknown::<E>("block_role", tag))?;
            ObjectPredicate::BlockRelation {
                role,
                input: decoder.u16()?,
            }
        }
        33 => ObjectPredicate::InSet {
            input: decoder.u16()?,
        },
        34 => ObjectPredicate::AttachedToPlayer {
            input: decoder.u16()?,
        },
        35 => ObjectPredicate::HasAttached(Box::new(decode_node(decoder, depth + 1, nodes)?)),
        59 => {
            let act = decoder.u8()?;
            let act = vizier_rules::PairAct::from_tag(act)
                .ok_or_else(|| crate::program_tags::unknown("pair act", act))?;
            let role = decoder.u8()?;
            let role = vizier_rules::PairRole::from_tag(role)
                .ok_or_else(|| crate::program_tags::unknown("pair role", role))?;
            ObjectPredicate::ActedWith {
                act,
                role,
                partner: Box::new(decode_node(decoder, depth + 1, nodes)?),
            }
        }
        57 => {
            let role = decoder.u8()?;
            let role = vizier_rules::BlockRole::from_tag(role)
                .ok_or_else(|| crate::program_tags::unknown("block role", role))?;
            ObjectPredicate::InBlockWith {
                role,
                member: Box::new(decode_node(decoder, depth + 1, nodes)?),
            }
        }
        60 => ObjectPredicate::SharesWithExiled {
            quality: decode_shared_quality(decoder)?,
            input: decoder.u16()?,
        },
        180 => decode_shares_with_present(decoder, depth, nodes)?,
        181 => decode_extreme_among_present(decoder, depth, nodes)?,
        58 => ObjectPredicate::PairedWith(Box::new(decode_node(decoder, depth + 1, nodes)?)),
        40 => ObjectPredicate::TargetsPermanent(Box::new(decode_node(decoder, depth + 1, nodes)?)),
        41 => ObjectPredicate::TargetsPlayer(decode_targeted_players(decoder)?),
        42 => decode_cast_from(decoder)?,
        43 => ObjectPredicate::DamagedThisTurnBy(decoder.u16()?),
        110 => ObjectPredicate::ConvokedSource(decoder.u16()?),
        44 => ObjectPredicate::DamagedPlayerThisTurn(decoder.u16()?),
        45 => ObjectPredicate::OwnedByOpponentOf(decoder.u16()?),
        201 => decode_counters_put(decoder)?,
        46 => {
            let tag = decoder.u8()?;
            ObjectPredicate::OnStack(
                vizier_rules::StackFact::from_tag(tag)
                    .ok_or_else(|| unknown::<E>("stack_fact", tag))?,
            )
        }
        47 => ObjectPredicate::AbilityOf(Box::new(decode_node(decoder, depth + 1, nodes)?)),
        48 => ObjectPredicate::NonManaActivatedAbility,
        56 => ObjectPredicate::HasBasicLandType,
        49 => {
            let activation = match decoder.u8()? {
                0 => false,
                1 => true,
                tag => return Err(unknown::<E>("mana_spent_from", tag)),
            };
            ObjectPredicate::ManaSpentFrom {
                activation,
                source: Box::new(decode_node(decoder, depth + 1, nodes)?),
            }
        }
        19 => {
            let tag = decoder.u8()?;
            let kind = if tag == 0 {
                None
            } else {
                Some(
                    vizier_rules::CounterKind::from_runtime_tag(i64::from(tag))
                        .ok_or_else(|| unknown::<E>("counter_kind", tag))?,
                )
            };
            let tag = decoder.u8()?;
            let comparison = vizier_rules::IntegerComparison::from_tag(tag)
                .ok_or_else(|| unknown::<E>("integer_comparison", tag))?;
            ObjectPredicate::CounterCount {
                kind,
                comparison,
                value: decoder.i64()?,
            }
        }
        24 => {
            let tag = decoder.u8()?;
            let number = vizier_rules::ObjectNumber::from_tag(tag)
                .ok_or_else(|| unknown::<E>("object_number", tag))?;
            let tag = decoder.u8()?;
            let comparison = vizier_rules::IntegerComparison::from_tag(tag)
                .ok_or_else(|| unknown::<E>("integer_comparison", tag))?;
            ObjectPredicate::CompareInput {
                number,
                comparison,
                input: decoder.u16()?,
            }
        }
        61 => {
            let tag = decoder.u8()?;
            let number = vizier_rules::ObjectNumber::from_tag(tag)
                .ok_or_else(|| unknown::<E>("object_number", tag))?;
            ObjectPredicate::ParityInput {
                number,
                input: decoder.u16()?,
            }
        }
        tag => return Err(unknown("object_predicate", tag)),
    })
}

fn decode_targeted_players<E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<TargetedPlayers, E> {
    Ok(match decoder.u8()? {
        1 => TargetedPlayers::Any,
        2 => TargetedPlayers::Player(decoder.u16()?),
        3 => TargetedPlayers::OpponentOf(decoder.u16()?),
        tag => return Err(unknown("targeted_players", tag)),
    })
}

fn decode_shares_with_present<E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
    depth: usize,
    nodes: &mut usize,
) -> Result<ObjectPredicate, E> {
    let quality = decode_shared_quality(decoder)?;
    let tag = decoder.u8()?;
    let with = SharedWith::from_tag(tag)
        .filter(|with| matches!(with, SharedWith::AnyOf | SharedWith::AnotherOf))
        .ok_or_else(|| unknown::<E>("shared_with", tag))?;
    let tag = decoder.u8()?;
    let set =
        vizier_rules::PresentSet::from_tag(tag).ok_or_else(|| unknown::<E>("present_set", tag))?;
    Ok(ObjectPredicate::SharesWithPresent {
        quality,
        with,
        set,
        member: Box::new(decode_node(decoder, depth + 1, nodes)?),
    })
}

fn decode_extreme_among_present<E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
    depth: usize,
    nodes: &mut usize,
) -> Result<ObjectPredicate, E> {
    let tag = decoder.u8()?;
    let number = vizier_rules::ObjectNumber::from_tag(tag)
        .ok_or_else(|| unknown::<E>("object_number", tag))?;
    let highest = match decoder.u8()? {
        0 => false,
        1 => true,
        tag => return Err(unknown("extreme_among_present", tag)),
    };
    Ok(ObjectPredicate::ExtremeAmongPresent {
        number,
        highest,
        member: Box::new(decode_node(decoder, depth + 1, nodes)?),
    })
}

fn decode_counters_put<E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<ObjectPredicate, E> {
    let by = match decoder.u8()? {
        0 => None,
        1 => Some(decoder.u16()?),
        tag => return Err(unknown::<E>("counters_put_actor", tag)),
    };
    let kind = match decoder.u8()? {
        0 => None,
        tag => Some(
            vizier_rules::CounterKind::from_runtime_tag(i64::from(tag))
                .ok_or_else(|| unknown::<E>("counter_kind", tag))?,
        ),
    };
    Ok(ObjectPredicate::CountersPut { by, kind })
}

fn decode_cast_from<E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<ObjectPredicate, E> {
    let tag = decoder.u8()?;
    let zone = CastZone::from_tag(tag).ok_or_else(|| unknown::<E>("cast_zone", tag))?;
    let owner = match decoder.u8()? {
        0 => CastZoneOwner::Any,
        1 => CastZoneOwner::Caster,
        2 => CastZoneOwner::Player(decoder.u16()?),
        tag => return Err(unknown("cast_zone_owner", tag)),
    };
    let by = if decoder.bool()? {
        Some(decoder.u16()?)
    } else {
        None
    };
    Ok(ObjectPredicate::CastFrom { zone, owner, by })
}

/// The general form of the shared quality atom. Tag 28 is the only encoding
/// of the name of one object, so this one refuses it.
fn decode_shared_quality<E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<SharedQuality, E> {
    let tag = decoder.u8()?;
    if tag == SHARED_CARD_TYPE_AMONG_TAG {
        return Ok(SharedQuality::CardTypeAmong(decoder.u8()?));
    }
    match ObjectMeasure::from_tag(tag) {
        Some(ObjectMeasure::Quality(quality)) => Ok(SharedQuality::Of(quality)),
        Some(ObjectMeasure::Number(_) | ObjectMeasure::Counters(_)) | None => {
            Err(unknown("shared_quality", tag))
        }
    }
}

fn decode_shares<E: From<CodecError>>(decoder: &mut Decoder<'_, E>) -> Result<ObjectPredicate, E> {
    let quality = decode_shared_quality(decoder)?;
    let tag = decoder.u8()?;
    let with = SharedWith::from_tag(tag).ok_or_else(|| unknown::<E>("shared_with", tag))?;
    if quality == SharedQuality::Of(ObjectQuality::Name) && with == SharedWith::Object {
        return Err(unknown("shared_with", tag));
    }
    Ok(ObjectPredicate::Shares {
        quality,
        with,
        input: decoder.u16()?,
    })
}
