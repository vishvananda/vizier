use vizier_rules::{OperationIr as Operation, Register};

use super::{
    CodecError, Decoder, Encoder, decode_register, decode_register_array, encode_register,
    encode_registers,
};
use crate::program_tags::{decode_integer_comparison, decode_integer_division_rounding, unknown};

pub(crate) fn decode<Q, A, C, E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
    tag: u8,
) -> Result<Option<Operation<Q, A, C>>, E> {
    let operation = match tag {
        10 => {
            let [out, left, right] = decode_register_array(decoder)?;
            Operation::CheckedSubtractFloorZero { out, left, right }
        }
        24 => {
            let [out, left, right] = decode_register_array(decoder)?;
            Operation::CompareInt {
                out,
                left,
                right,
                comparison: decode_integer_comparison(decoder.u8()?)?,
            }
        }
        25 => {
            let [out, dividend, divisor] = decode_register_array(decoder)?;
            Operation::CheckedDivide {
                out,
                dividend,
                divisor,
                rounding: decode_integer_division_rounding(decoder.u8()?)?,
            }
        }
        26 => {
            let values = decoder.vec(decode_register)?;
            let [out, input]: [Register; 2] = values
                .try_into()
                .map_err(|_| E::from(CodecError::InvalidReference))?;
            Operation::CheckedNegate { out, input }
        }
        32 => {
            let [out, left, right] = decode_register_array(decoder)?;
            Operation::CheckedMultiply { out, left, right }
        }
        33 => {
            let [out, left, right] = decode_register_array(decoder)?;
            Operation::CheckedAdd { out, left, right }
        }
        34 => {
            let [out, left, right] = decode_register_array(decoder)?;
            Operation::CheckedSubtract { out, left, right }
        }
        57 => {
            let out = decode_register(decoder)?;
            let tag = decoder.u8()?;
            Operation::IntegerFunction {
                out,
                function: vizier_rules::IntegerFunction::from_tag(tag)
                    .ok_or_else(|| unknown::<E>("integer_function", tag))?,
                inputs: decoder.vec(decode_register)?,
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(operation))
}

pub(crate) fn encode<Q, A, C, E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    operation: &Operation<Q, A, C>,
) -> Result<(), E> {
    match operation {
        Operation::CheckedSubtractFloorZero { out, left, right } => {
            encoder.u8(10);
            encode_registers(encoder, &[*out, *left, *right])?;
        }
        Operation::CompareInt {
            out,
            left,
            right,
            comparison,
        } => {
            encoder.u8(24);
            encode_registers(encoder, &[*out, *left, *right])?;
            encoder.u8(comparison.tag());
        }
        Operation::CheckedDivide {
            out,
            dividend,
            divisor,
            rounding,
        } => {
            encoder.u8(25);
            encode_registers(encoder, &[*out, *dividend, *divisor])?;
            encoder.u8(rounding.tag());
        }
        Operation::CheckedNegate { out, input } => {
            encoder.u8(26);
            encode_registers(encoder, &[*out, *input])?;
        }
        Operation::CheckedMultiply { out, left, right } => {
            encoder.u8(32);
            encode_registers(encoder, &[*out, *left, *right])?;
        }
        Operation::CheckedAdd { out, left, right } => {
            encoder.u8(33);
            encode_registers(encoder, &[*out, *left, *right])?;
        }
        Operation::CheckedSubtract { out, left, right } => {
            encoder.u8(34);
            encode_registers(encoder, &[*out, *left, *right])?;
        }
        Operation::IntegerFunction {
            out,
            function,
            inputs,
        } => {
            encoder.u8(57);
            encode_register(encoder, *out)?;
            encoder.u8(function.tag());
            encode_registers(encoder, inputs)?;
        }
        _ => unreachable!("checked arithmetic dispatcher only accepts arithmetic operations"),
    }
    Ok(())
}
