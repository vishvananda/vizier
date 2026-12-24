//! The operands of a payment instruction.

use vizier_rules::{
    ManaCostColor, ManaCostOperand, ManaCostSymbol, OperationIr as Operation, Register,
};

use super::{CodecError, Decoder, Encoder, decode_register, encode_register, unknown};

pub(crate) fn encode<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    out: Register,
    cost: &ManaCostOperand,
    payer: Register,
) -> Result<(), E> {
    if cost.repeated {
        encoder.u8(REPEATED);
    } else if cost.any {
        encoder.u8(ANY_AMOUNT);
    } else if let Some(of) = cost.of {
        encoder.u8(OF_OBJECT);
        encoder.u8(u8::from(cost.mandatory));
        encode_register(encoder, of)?;
        encoder.u32(cost.less);
    } else {
        encoder.u8(if cost.mandatory { MANDATORY } else { 7 });
    }
    encode_register(encoder, out)?;
    encode_register(encoder, payer)?;
    encoder.len(cost.symbols.len())?;
    for symbol in &cost.symbols {
        encode_symbol(encoder, *symbol);
    }
    encoder.option(cost.generic.as_ref(), |encoder, generic| {
        encode_register(encoder, *generic)
    })
}

/// The operation tag of a payment that the instruction requires.
pub(crate) const MANDATORY: u8 = 52;
/// The operation tag of a payment of an object's mana cost.
pub(crate) const OF_OBJECT: u8 = 53;

/// The operation tag of a payment of any amount of mana.
pub(crate) const ANY_AMOUNT: u8 = 54;

/// The operation tag of a payment of one mana cost a chosen number of times.
pub(crate) const REPEATED: u8 = 56;

/// The payment whose tag is `REPEATED`.
pub(crate) fn decode_repeated<Q, A, C, E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<Operation<Q, A, C>, E> {
    let mut operation = decode(decoder, false)?;
    if let Operation::PayCost { cost, .. } = &mut operation {
        cost.repeated = true;
    }
    Ok(operation)
}

/// The payment whose tag is `ANY_AMOUNT`.
pub(crate) fn decode_any_amount<Q, A, C, E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<Operation<Q, A, C>, E> {
    let mut operation = decode(decoder, false)?;
    if let Operation::PayCost { cost, .. } = &mut operation {
        cost.any = true;
    }
    Ok(operation)
}

/// The payment whose tag is `OF_OBJECT`.
pub(crate) fn decode_of_object<Q, A, C, E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<Operation<Q, A, C>, E> {
    let mandatory = match decoder.u8()? {
        0 => false,
        1 => true,
        tag => return Err(unknown("payment requirement", tag)),
    };
    let of = decode_register(decoder)?;
    let less = decoder.u32()?;
    let mut operation = decode(decoder, mandatory)?;
    if let Operation::PayCost { cost, .. } = &mut operation {
        cost.of = Some(of);
        cost.less = less;
    }
    Ok(operation)
}

pub(crate) fn decode<Q, A, C, E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
    mandatory: bool,
) -> Result<Operation<Q, A, C>, E> {
    let out = decode_register(decoder)?;
    let payer = decode_register(decoder)?;
    let symbols = decoder.vec(decode_symbol)?;
    let generic = decoder.option(decode_register)?;
    Ok(Operation::PayCost {
        out,
        cost: ManaCostOperand {
            symbols,
            generic,
            mandatory,
            of: None,
            less: 0,
            any: false,
            repeated: false,
        },
        payer,
    })
}

fn encode_symbol<E: From<CodecError>>(encoder: &mut Encoder<E>, symbol: ManaCostSymbol) {
    match symbol {
        ManaCostSymbol::Generic(amount) => {
            encoder.u8(1);
            encoder.u32(amount);
        }
        ManaCostSymbol::Colored(color) => {
            encoder.u8(2);
            encoder.u8(color.tag());
        }
        ManaCostSymbol::Hybrid(first, second) => {
            encoder.u8(3);
            encoder.u8(first.tag());
            encoder.u8(second.tag());
        }
        ManaCostSymbol::Colorless => encoder.u8(4),
        ManaCostSymbol::Snow => encoder.u8(5),
    }
}

fn decode_symbol<E: From<CodecError>>(decoder: &mut Decoder<'_, E>) -> Result<ManaCostSymbol, E> {
    let tag = decoder.u8()?;
    Ok(match tag {
        1 => ManaCostSymbol::Generic(decoder.u32()?),
        2 => ManaCostSymbol::Colored(decode_color(decoder)?),
        3 => ManaCostSymbol::Hybrid(decode_color(decoder)?, decode_color(decoder)?),
        4 => ManaCostSymbol::Colorless,
        5 => ManaCostSymbol::Snow,
        _ => return Err(unknown("mana_cost_symbol", tag)),
    })
}

fn decode_color<E: From<CodecError>>(decoder: &mut Decoder<'_, E>) -> Result<ManaCostColor, E> {
    let tag = decoder.u8()?;
    ManaCostColor::from_tag(tag).ok_or_else(|| unknown("mana_cost_color", tag))
}
