use vizier_rules::{
    DamageChange, DamageCounters, DamageMatch, DamageParty, DamageRule, DamageSourceKind,
    DamageThreshold, OperationIr as Operation, PreventedDamage, ProtectedPlayers, Register,
};
// Stable typed rule metadata and scalar-object collection construction.

use super::{CodecError, Decoder, Encoder, decode_register, encode_register, unknown};
use crate::encode_vec;
use crate::program_predicate::{decode_predicate, encode_predicate};
use crate::program_values::encode_registers;

/// Where a graveyard exile applies and the counters of the arrival. Bit 0 is
/// a move from the battlefield only, and bit 1 states that counters follow.
pub(crate) fn encode_exile_arrival<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    from_battlefield: bool,
    counters: Option<(vizier_rules::CounterKind, u8)>,
) {
    encoder.u8(u8::from(from_battlefield) | u8::from(counters.is_some()) << 1);
    if let Some((kind, count)) = counters {
        encoder.u8(kind.tag());
        encoder.u8(count);
    }
}

pub(crate) fn encode_damage_rule<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    rule: &DamageRule<Register>,
) -> Result<(), E> {
    let (change, value) = rule.change.tags();
    // The two high bits of the change tag say that counters follow the events
    // and that a threshold follows the value.
    encoder.u8(change
        | if rule.counters.is_some() { 0x80 } else { 0 }
        | if rule.threshold.is_some() { 0x40 } else { 0 });
    encoder.u32(value);
    if let Some(threshold) = rule.threshold {
        let (form, bound) = threshold.tags();
        encoder.u8(form);
        encoder.u32(bound);
    }
    encode_vec(encoder, &rule.events, |encoder, event| {
        encoder.i64(event.damage.tag());
        encoder.u8(event.source_kind.tag());
        encode_damage_party(encoder, &event.source)?;
        encoder.i64(event.players.tag());
        encoder.option(event.objects.as_ref(), encode_damage_party)
    })?;
    if let Some(counters) = rule.counters {
        let (kind, remove, form, count) = counters.tags();
        encoder.i64(kind);
        encoder.u8(remove);
        encoder.u8(form);
        encoder.u32(count);
    }
    Ok(())
}

fn encode_damage_party<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    party: &DamageParty<Register>,
) -> Result<(), E> {
    match party {
        DamageParty::Any => encoder.u8(0),
        DamageParty::Host => encoder.u8(1),
        DamageParty::OfThosePlayers => encoder.u8(22),
        DamageParty::Described { predicate, inputs } => {
            encoder.u8(2);
            encode_predicate(encoder, predicate)?;
            encode_registers(encoder, inputs)?;
        }
    }
    Ok(())
}

fn decode_damage_rule<E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<DamageRule<Register>, E> {
    let tag = decoder.u8()?;
    let (tag, counted, measured) = (tag & 0x3f, tag & 0x80 != 0, tag & 0x40 != 0);
    let change = DamageChange::from_tags(tag, decoder.u32()?)
        .ok_or_else(|| unknown::<E>("damage_change", tag))?;
    let threshold = if measured {
        let form = decoder.u8()?;
        Some(
            DamageThreshold::from_tags(form, decoder.u32()?)
                .ok_or_else(|| unknown::<E>("damage_threshold", form))?,
        )
    } else {
        None
    };
    let events = decoder.vec(|decoder| {
        let damage = PreventedDamage::from_tag(decoder.i64()?)
            .ok_or_else(|| unknown::<E>("damage_kind", u8::MAX))?;
        let tag = decoder.u8()?;
        let source_kind = DamageSourceKind::from_tag(tag)
            .ok_or_else(|| unknown::<E>("damage_source_kind", tag))?;
        let source = decode_damage_party(decoder)?;
        let players = ProtectedPlayers::from_tag(decoder.i64()?)
            .ok_or_else(|| unknown::<E>("damage_players", u8::MAX))?;
        Ok(DamageMatch {
            damage,
            source_kind,
            source,
            players,
            objects: decoder.option(decode_damage_party)?,
        })
    })?;
    let counters = if counted {
        let kind = decoder.i64()?;
        let remove = decoder.u8()?;
        let form = decoder.u8()?;
        Some(
            DamageCounters::from_tags(kind, remove, form, decoder.u32()?)
                .ok_or_else(|| unknown::<E>("damage_counters", form))?,
        )
    } else {
        None
    };
    Ok(DamageRule {
        events,
        threshold,
        change,
        counters,
    })
}

fn decode_damage_party<E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<DamageParty<Register>, E> {
    Ok(match decoder.u8()? {
        0 => DamageParty::Any,
        1 => DamageParty::Host,
        22 => DamageParty::OfThosePlayers,
        2 => DamageParty::Described {
            predicate: decode_predicate(decoder)?,
            inputs: decoder.vec(decode_register)?,
        },
        tag => return Err(unknown("damage_party", tag)),
    })
}

pub(crate) fn encode<Q, A, C, E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    operation: &Operation<Q, A, C>,
) -> Result<(), E> {
    let (tag, out, value) = match operation {
        Operation::ConstVoteDomain { out, value } => {
            encoder.u8(40);
            encode_register(encoder, *out)?;
            return super::voting::encode_domain(encoder, value);
        }
        Operation::ConstEntryValueDomain { out, value } => (36, out, value.tag()),
        Operation::ConstCapturedRule { out, value } => (37, out, value.tag()),
        Operation::ConstCombatMembership { out, value } => (38, out, value.tag()),
        Operation::AsObjectSet { out, input } => {
            encoder.u8(39);
            encode_register(encoder, *out)?;
            return encode_register(encoder, *input);
        }
        _ => unreachable!("typed rule operand"),
    };
    encoder.u8(tag);
    encode_register(encoder, *out)?;
    encoder.u8(value);
    Ok(())
}

pub(crate) fn decode<Q, A, C, E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
    tag: u8,
) -> Result<Option<Operation<Q, A, C>>, E> {
    Ok(Some(match tag {
        40 => Operation::ConstVoteDomain {
            out: decode_register(decoder)?,
            value: super::voting::decode_domain(decoder)?,
        },
        36 => Operation::ConstEntryValueDomain {
            out: decode_register(decoder)?,
            value: {
                let tag = decoder.u8()?;
                vizier_rules::EntryValueKind::from_tag(tag)
                    .ok_or_else(|| unknown("entry_value_domain", tag))?
            },
        },
        37 => Operation::ConstCapturedRule {
            out: decode_register(decoder)?,
            value: {
                let tag = decoder.u8()?;
                vizier_rules::CapturedRuleKind::from_tag(tag)
                    .ok_or_else(|| unknown("captured_rule", tag))?
            },
        },
        38 => Operation::ConstCombatMembership {
            out: decode_register(decoder)?,
            value: {
                let tag = decoder.u8()?;
                vizier_rules::CombatMembershipKind::from_tag(tag)
                    .ok_or_else(|| unknown("combat_membership", tag))?
            },
        },
        51 => {
            let predicate = decoder.option(crate::program_predicate::decode_predicate)?;
            let inputs = decoder.vec(crate::program_values::decode_register)?;
            let cards_only = decoder.bool()?;
            let flags = decoder.u8()?;
            if flags > 3 {
                return Err(unknown("graveyard_exile_flags", flags));
            }
            let counters = if flags & 2 == 0 {
                None
            } else {
                let tag = decoder.u8()?;
                let kind = vizier_rules::CounterKind::from_runtime_tag(i64::from(tag))
                    .ok_or_else(|| unknown("counter_kind", tag))?;
                Some((kind, decoder.u8()?))
            };
            Operation::EmitGraveyardExile {
                predicate,
                inputs,
                cards_only,
                from_battlefield: flags & 1 != 0,
                counters,
            }
        }
        49 => Operation::EmitDamageRule {
            rule: Box::new(decode_damage_rule(decoder)?),
        },
        39 => Operation::AsObjectSet {
            out: decode_register(decoder)?,
            input: decode_register(decoder)?,
        },
        _ => return Ok(None),
    }))
}
