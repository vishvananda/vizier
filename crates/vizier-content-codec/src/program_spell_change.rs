//! The operands of `ChangeSpell`: the changes and the next spell they await.

#![forbid(clippy::wildcard_enum_match_arm)]

use crate::program_predicate::{decode_predicate, encode_predicate};
use crate::program_tags::unknown;
use crate::{CodecError, Decoder, Encoder, encode_vec};
use vizier_rules::{
    CastOrigin, CounterKind, KeywordCast, NextSpell, ProhibitedPlayers, ResolveInstead,
    SpellAbility, SpellAffinity, SpellChange, SpellFrequency, StandingSpan, StandingSpells,
};

/// The tag of an awaiting effect whose cast is from one zone. It is above the
/// tags of the two Boolean values and of the static rules.
const AWAITED_FROM_A_ZONE: u8 = 5;

pub(super) fn encode_next_spell<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    next: Option<&NextSpell>,
) -> Result<(), E> {
    encoder.option(next, |encoder, next| {
        encoder.option(next.predicate.as_ref(), |encoder, predicate| {
            encode_predicate(encoder, predicate)
        })?;
        // A tag above the two Boolean values marks a static rule, so the
        // bytes of an awaiting effect do not change.
        if let Some(standing) = next.standing {
            encoder.u8(standing.span.tag());
            encoder.u8(standing.players.tag());
            encoder.u8(standing.frequency.tag());
            encoder.u8(standing.origin.map_or(0, CastOrigin::tag));
        } else if let Some(origin) = next.origin {
            encoder.u8(AWAITED_FROM_A_ZONE);
            encoder.bool(next.this_turn);
            encoder.u8(origin.tag());
        } else {
            encoder.bool(next.this_turn);
        }
        Ok(())
    })
}

pub(super) fn decode_next_spell<E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<Option<NextSpell>, E> {
    decoder.option(|decoder| {
        let predicate = decoder.option(decode_predicate)?;
        let mut awaited_origin = None;
        let (this_turn, standing) = match decoder.u8()? {
            0 => (false, None),
            1 => (true, None),
            AWAITED_FROM_A_ZONE => {
                let this_turn = decoder.bool()?;
                let tag = decoder.u8()?;
                awaited_origin = Some(
                    CastOrigin::from_tag(tag).ok_or_else(|| unknown::<E>("spell_origin", tag))?,
                );
                (this_turn, None)
            }
            tag @ 2..=4 => {
                let span = StandingSpan::from_tag(tag)
                    .ok_or_else(|| unknown::<E>("next_spell_span", tag))?;
                let players = decoder.u8()?;
                let frequency = decoder.u8()?;
                let origin = match decoder.u8()? {
                    0 => None,
                    tag => Some(
                        CastOrigin::from_tag(tag)
                            .ok_or_else(|| unknown::<E>("spell_origin", tag))?,
                    ),
                };
                (
                    false,
                    Some(StandingSpells {
                        players: ProhibitedPlayers::from_tag(players)
                            .ok_or_else(|| unknown::<E>("spell_rule_players", players))?,
                        frequency: SpellFrequency::from_tag(frequency)
                            .ok_or_else(|| unknown::<E>("spell_frequency", frequency))?,
                        origin,
                        span,
                    }),
                )
            }
            tag => return Err(unknown::<E>("next_spell_span", tag)),
        };
        Ok(NextSpell {
            predicate,
            this_turn,
            standing,
            origin: awaited_origin,
        })
    })
}

pub(super) fn encode_spell_changes<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    changes: &[SpellChange],
) -> Result<(), E> {
    encode_vec(encoder, changes, |encoder, change| {
        encoder.u8(change.tag());
        match change {
            SpellChange::CantBeCounteredBySpells { colors } => encoder.u8(*colors),
            SpellChange::CantBeCountered
            | SpellChange::AsThoughFlash
            | SpellChange::OfferLifeByManaValue
            | SpellChange::EntersTapped
            | SpellChange::ReduceGenericRead => {}
            SpellChange::ReduceGeneric(amount) | SpellChange::IncreaseGeneric(amount) => {
                encoder.u32(*amount);
            }
            SpellChange::EntersWithCounters { kind, count } => {
                encoder.u8(kind.tag());
                encoder.u16(*count);
            }
            SpellChange::EntersWithCountersRead { kind } => encoder.u8(kind.tag()),
            SpellChange::GrantAbility(ability) => encode_spell_ability(encoder, ability)?,
            SpellChange::KeywordCost {
                cast,
                increase,
                amount,
            } => {
                encoder.u8(cast.tag());
                encoder.u8(u8::from(*increase));
                encoder.u32(*amount);
            }
            SpellChange::ResolvesInstead(ResolveInstead::Plotted) => encoder.u8(1),
            SpellChange::ResolvesInstead(ResolveInstead::Suspended(counters)) => {
                encoder.u8(2);
                encoder.u16(*counters);
            }
            SpellChange::ResolvesInstead(ResolveInstead::Hand) => encoder.u8(3),
            SpellChange::ResolvesInstead(ResolveInstead::Exiled) => encoder.u8(4),
        }
        Ok(())
    })
}

fn encode_spell_ability<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    ability: &SpellAbility,
) -> Result<(), E> {
    encoder.u8(ability.tag());
    match ability {
        SpellAbility::Affinity(quality) => {
            encoder.u8(quality.tag());
            match quality {
                SpellAffinity::PermanentType(bit) => encoder.u8(*bit),
                SpellAffinity::Subtype(name) => encoder.string(name)?,
                SpellAffinity::Tokens => {}
            }
        }
        SpellAbility::Convoke
        | SpellAbility::Improvise
        | SpellAbility::Undaunted
        | SpellAbility::Cascade
        | SpellAbility::Storm
        | SpellAbility::Delve
        | SpellAbility::Replicate
        | SpellAbility::Emerge
        | SpellAbility::Demonstrate
        | SpellAbility::Ripple
        | SpellAbility::Rebound => {}
        SpellAbility::Casualty(power) => encoder.u32(u32::from(*power)),
        SpellAbility::Prowl(mana) | SpellAbility::Freerunning(mana) => {
            for count in mana {
                encoder.u8(*count);
            }
        }
    }
    Ok(())
}

fn decode_spell_ability<E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<SpellAbility, E> {
    Ok(match decoder.u8()? {
        1 => SpellAbility::Convoke,
        2 => SpellAbility::Improvise,
        3 => SpellAbility::Undaunted,
        4 => SpellAbility::Affinity(match decoder.u8()? {
            1 => SpellAffinity::PermanentType(decoder.u8()?),
            2 => SpellAffinity::Subtype(decoder.string()?),
            3 => SpellAffinity::Tokens,
            tag => return Err(unknown::<E>("spell_affinity", tag)),
        }),
        5 => SpellAbility::Cascade,
        6 => SpellAbility::Storm,
        7 => SpellAbility::Delve,
        8 => SpellAbility::Replicate,
        9 => SpellAbility::Emerge,
        10 => SpellAbility::Demonstrate,
        11 => SpellAbility::Ripple,
        12 => SpellAbility::Rebound,
        32 => {
            let power = decoder.u32()?;
            SpellAbility::Casualty(
                u16::try_from(power).map_err(|_| unknown::<E>("casualty_power", 0))?,
            )
        }
        tag @ (33 | 34) => {
            let mut mana = [0_u8; 7];
            for count in &mut mana {
                *count = decoder.u8()?;
            }
            if tag == 33 {
                SpellAbility::Prowl(mana)
            } else {
                SpellAbility::Freerunning(mana)
            }
        }
        tag => return Err(unknown::<E>("spell_ability", tag)),
    })
}

pub(super) fn decode_spell_change<E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<SpellChange, E> {
    Ok(match decoder.u8()? {
        1 => SpellChange::CantBeCountered,
        2 => SpellChange::ReduceGeneric(decoder.u32()?),
        3 => SpellChange::IncreaseGeneric(decoder.u32()?),
        4 => {
            let tag = decoder.u8()?;
            SpellChange::EntersWithCounters {
                kind: CounterKind::from_runtime_tag(i64::from(tag))
                    .ok_or_else(|| unknown::<E>("counter_kind", tag))?,
                count: decoder.u16()?,
            }
        }
        5 => SpellChange::GrantAbility(decode_spell_ability(decoder)?),
        6 => SpellChange::AsThoughFlash,
        7 => SpellChange::EntersTapped,
        8 => SpellChange::ReduceGenericRead,
        9 => {
            let tag = decoder.u8()?;
            let cast =
                KeywordCast::from_tag(tag).ok_or_else(|| unknown::<E>("keyword_cast", tag))?;
            let increase = match decoder.u8()? {
                0 => false,
                1 => true,
                tag => return Err(unknown::<E>("keyword_cost_direction", tag)),
            };
            SpellChange::KeywordCost {
                cast,
                increase,
                amount: decoder.u32()?,
            }
        }
        10 => {
            let tag = decoder.u8()?;
            SpellChange::EntersWithCountersRead {
                kind: CounterKind::from_runtime_tag(i64::from(tag))
                    .ok_or_else(|| unknown::<E>("counter_kind", tag))?,
            }
        }
        11 => SpellChange::ResolvesInstead(match decoder.u8()? {
            1 => ResolveInstead::Plotted,
            2 => ResolveInstead::Suspended(decoder.u16()?),
            3 => ResolveInstead::Hand,
            4 => ResolveInstead::Exiled,
            tag => return Err(unknown::<E>("resolve_instead", tag)),
        }),
        12 => {
            let colors = decoder.u8()?;
            if !(1..=31).contains(&colors) {
                return Err(unknown::<E>("countering_spell_colors", colors));
            }
            SpellChange::CantBeCounteredBySpells { colors }
        }
        13 => SpellChange::OfferLifeByManaValue,
        tag => return Err(unknown::<E>("spell_change", tag)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_spell_offer_preserves_tags_and_refuses_unknown_changes() {
        let changes = [
            SpellChange::AsThoughFlash,
            SpellChange::CantBeCounteredBySpells { colors: 1 },
            SpellChange::OfferLifeByManaValue,
            SpellChange::EntersTapped,
        ];
        let mut encoder = Encoder::<CodecError>::default();
        encode_spell_changes(&mut encoder, &changes).unwrap();
        let bytes = encoder.finish();
        assert_eq!(&bytes[4..], &[6, 12, 1, 13, 7]);
        let mut decoder = Decoder::<CodecError>::new(&bytes).unwrap();
        assert_eq!(decoder.u32().unwrap(), 4);
        for change in changes {
            assert_eq!(decode_spell_change(&mut decoder).unwrap(), change);
        }
        decoder.finish().unwrap();
        for bytes in [[0], [255]] {
            let mut decoder = Decoder::<CodecError>::new(&bytes).unwrap();
            assert!(decode_spell_change(&mut decoder).is_err());
        }
    }

    #[test]
    fn granted_combat_costs_preserve_mana_and_reject_bad_tags_and_lengths() {
        let changes = [
            SpellChange::GrantAbility(SpellAbility::Prowl([2, 0, 0, 0, 1, 0, 0])),
            SpellChange::GrantAbility(SpellAbility::Freerunning([0, 0, 0, 2, 0, 0, 0])),
        ];
        let mut encoder = Encoder::<CodecError>::default();
        encode_spell_changes(&mut encoder, &changes).unwrap();
        let bytes = encoder.finish();
        assert_eq!(
            &bytes[4..],
            &[5, 33, 2, 0, 0, 0, 1, 0, 0, 5, 34, 0, 0, 0, 2, 0, 0, 0]
        );
        let mut decoder = Decoder::<CodecError>::new(&bytes).unwrap();
        assert_eq!(decoder.u32().unwrap(), 2);
        for change in changes {
            assert_eq!(decode_spell_change(&mut decoder).unwrap(), change);
        }
        decoder.finish().unwrap();
        for malformed in [&[5, 255][..], &[5, 33, 1], &[5, 34, 1, 2, 3, 4, 5, 6]] {
            let mut decoder = Decoder::<CodecError>::new(malformed).unwrap();
            assert!(decode_spell_change(&mut decoder).is_err());
        }
    }

    #[test]
    fn countering_spell_color_masks_keep_previous_tags_and_refuse_unknowns() {
        let changes = [
            SpellChange::CantBeCountered,
            SpellChange::CantBeCounteredBySpells { colors: 6 },
            SpellChange::AsThoughFlash,
        ];
        let mut encoder = Encoder::<CodecError>::default();
        encode_spell_changes(&mut encoder, &changes).unwrap();
        let bytes = encoder.finish();
        assert_eq!(&bytes[4..], &[1, 12, 6, 6]);
        let mut decoder = Decoder::<CodecError>::new(&bytes).unwrap();
        assert_eq!(decoder.u32().unwrap(), 3);
        for change in changes {
            assert_eq!(decode_spell_change(&mut decoder).unwrap(), change);
        }
        decoder.finish().unwrap();
        for bytes in [&[12, 0][..], &[12, 32], &[12, 255], &[12], &[255]] {
            let mut decoder = Decoder::<CodecError>::new(bytes).unwrap();
            assert!(decode_spell_change(&mut decoder).is_err());
        }
    }
}
