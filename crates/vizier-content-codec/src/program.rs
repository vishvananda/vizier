//! Shared bounded structural program codec with game-owned leaf vocabularies.
//!
//! A game supplies its query, action and contribution leaves through
//! [`Leaf`]; operation shapes, registers, captures and capabilities are
//! encoded here for every game.
use crate::program_predicate::{decode_predicate, encode_predicate};
use crate::program_spell_change::{
    decode_next_spell, decode_spell_change, encode_next_spell, encode_spell_changes,
};
use crate::program_tags::{
    decision_tag, decode_decision, decode_iteration_authority, decode_restriction_kind,
    decode_selector, iteration_authority_tag, selector_tag, unknown,
};
use crate::program_values::{decode_register_array, encode_registers};
use crate::{CodecError, Decoder, Encoder, encode_vec};
use vizier_rules::{
    OperationIr as Operation, ProgramAction, ProgramIr as Program, ProposalKind, RegionKind,
    Register, ScheduleBoundaryKind,
};

pub use crate::program_capabilities::{
    decode_capabilities, decode_capability, encode_capabilities, encode_capability,
};
pub use crate::program_duration::{decode_duration_kind, encode_duration_kind};
pub use crate::program_leaf::{Leaf, decode_action_tag, encode_action_tag};
pub use crate::program_tags::{
    decode_program_kind, decode_proposal_kind, decode_schedule_boundary_kind, decode_value_type,
    program_kind_tag, proposal_kind_tag, schedule_boundary_kind_tag, value_type_tag,
};
pub use crate::program_values::{decode_capture, decode_register, encode_capture, encode_register};

/// A zone of a counted move; zero names any zone.
fn decode_history_zone<E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<Option<vizier_rules::HistoryZone>, E> {
    let tag = decoder.u8()?;
    if tag == 0 {
        return Ok(None);
    }
    vizier_rules::HistoryZone::from_tag(tag)
        .map(Some)
        .ok_or_else(|| unknown::<E>("history_zone", tag))
}

#[path = "program_arithmetic.rs"]
mod arithmetic;
#[path = "program_payment.rs"]
mod payment;
#[path = "program_rule_operands.rs"]
mod rule_operands;
#[path = "program_voting.rs"]
mod voting;
const MAX_OPERATION_DEPTH: usize = 64;
/// Writes a program and every nested operation.
///
/// # Errors
/// [`CodecError::LimitExceeded`] past the nesting limit, or
/// [`CodecError::Capacity`] for an oversized list.
pub fn encode_program<Q: Leaf<E>, A: Leaf<E> + ProgramAction, C: Leaf<E>, E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    program: &Program<Q, A, C>,
) -> Result<(), E> {
    encoder.u16(program.version);
    encoder.u16(program.continuation_version);
    encoder.u8(program_kind_tag(program.kind));
    encode_vec(encoder, &program.parameters, |encoder, value| {
        encode_register(encoder, *value)
    })?;
    encode_vec(encoder, &program.captures, |encoder, value| {
        encode_capture(encoder, *value)
    })?;
    encode_capabilities(encoder, &program.required_capabilities)?;
    encode_operations(encoder, &program.operations, 0)
}

/// Reads a program, refusing unknown tags, repeated capabilities and nesting
/// past the limit before any game admission runs.
///
/// # Errors
/// [`CodecError::UnknownTag`], [`CodecError::InvalidReference`],
/// [`CodecError::LimitExceeded`], or a leaf's error.
pub fn decode_program<Q: Leaf<E>, A: Leaf<E> + ProgramAction, C: Leaf<E>, E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<Program<Q, A, C>, E> {
    Ok(Program {
        version: decoder.u16()?,
        continuation_version: decoder.u16()?,
        kind: decode_program_kind(decoder.u8()?)?,
        parameters: decoder.vec(decode_register)?,
        captures: decoder.vec(decode_capture)?,
        required_capabilities: decode_capabilities(decoder)?,
        operations: decode_operations::<Q, A, C, E>(decoder, 0)?,
    })
}

/// # Errors
/// As [`encode_program`]; `depth` counts enclosing blocks.
pub fn encode_operations<
    Q: Leaf<E>,
    A: Leaf<E> + ProgramAction,
    C: Leaf<E>,
    E: From<CodecError>,
>(
    encoder: &mut Encoder<E>,
    operations: &[Operation<Q, A, C>],
    depth: usize,
) -> Result<(), E> {
    if depth > MAX_OPERATION_DEPTH {
        return Err(E::from(CodecError::LimitExceeded));
    }
    encoder.len(operations.len())?;
    for operation in operations {
        encode_operation(encoder, operation, depth)?;
    }
    Ok(())
}

/// # Errors
/// As [`decode_program`]; `depth` counts enclosing blocks.
pub fn decode_operations<
    Q: Leaf<E>,
    A: Leaf<E> + ProgramAction,
    C: Leaf<E>,
    E: From<CodecError>,
>(
    decoder: &mut Decoder<'_, E>,
    depth: usize,
) -> Result<Vec<Operation<Q, A, C>>, E> {
    if depth > MAX_OPERATION_DEPTH {
        return Err(E::from(CodecError::LimitExceeded));
    }
    decoder.vec(|decoder| decode_operation::<Q, A, C, E>(decoder, depth))
}

/// # Errors
/// As [`encode_program`]; `depth` counts enclosing blocks.
pub fn encode_operation<Q: Leaf<E>, A: Leaf<E> + ProgramAction, C: Leaf<E>, E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    operation: &Operation<Q, A, C>,
    depth: usize,
) -> Result<(), E> {
    match operation {
        Operation::ConstInt { out, value } => {
            encoder.u8(1);
            encode_register(encoder, *out)?;
            encoder.i64(*value);
        }
        Operation::ConstBool { out, value } => {
            encoder.u8(19);
            encode_register(encoder, *out)?;
            encoder.bool(*value);
        }
        Operation::ConstDuration { out, value } => {
            encoder.u8(20);
            encode_register(encoder, *out)?;
            encode_duration_kind(encoder, value)?;
        }
        Operation::ConstScheduleBoundary { out, value } => {
            encode_schedule_boundary_constant(encoder, *out, *value)?;
        }
        Operation::ConstSubtype { out, value } => encode_subtype_constant(encoder, *out, value)?,
        operation @ (Operation::ConstEntryValueDomain { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }) => rule_operands::encode(encoder, operation)?,
        Operation::LoadCapture { out, capture_tag } => {
            encoder.u8(2);
            encode_register(encoder, *out)?;
            encoder.u16(*capture_tag);
        }
        Operation::Query { out, kind, inputs } => {
            encoder.u8(3);
            encode_register(encoder, *out)?;
            kind.encode(encoder);
            encode_registers(encoder, inputs)?;
        }
        Operation::ResolveRegion { out, kind, owner } => {
            encoder.u8(21);
            encode_register(encoder, *out)?;
            encoder.u8(region_kind_tag(*kind));
            encoder.option(owner.as_ref(), |encoder, owner| {
                encode_register(encoder, *owner)
            })?;
        }
        Operation::Select {
            out,
            selector,
            inputs,
            maximum,
        } => {
            encoder.u8(4);
            encode_register(encoder, *out)?;
            encoder.u8(selector_tag(*selector));
            encode_registers(encoder, inputs)?;
            encoder.u16(*maximum);
        }
        Operation::SelectMatching {
            out,
            objects,
            predicate,
            inputs,
            maximum,
        } => {
            encoder.u8(41);
            encode_register(encoder, *out)?;
            encode_register(encoder, *objects)?;
            encode_predicate(encoder, predicate)?;
            encode_registers(encoder, inputs)?;
            encoder.u16(*maximum);
        }
        Operation::SelectEntering {
            out,
            objects,
            predicate,
            inputs,
            maximum,
            owners_control,
        } => {
            encoder.u8(58);
            encode_register(encoder, *out)?;
            encode_register(encoder, *objects)?;
            encode_predicate(encoder, predicate)?;
            encode_registers(encoder, inputs)?;
            encoder.u16(*maximum);
            encoder.bool(*owners_control);
        }
        Operation::ChooseOutsideCard {
            player,
            predicate,
            inputs,
            also,
            top_of_library,
            reveal,
            continuation_slot,
        } => {
            encoder.u8(55);
            encode_register(encoder, *player)?;
            encode_predicate(encoder, predicate)?;
            encode_registers(encoder, inputs)?;
            encoder.option(also.as_ref(), |encoder, also| {
                encode_register(encoder, *also)
            })?;
            encoder.bool(*top_of_library);
            encoder.bool(*reveal);
            encoder.u16(*continuation_slot);
        }
        Operation::CountMoves {
            out,
            moves,
            predicate,
            inputs,
        } => {
            if let Some((from, to)) = moves.plain_moves() {
                encoder.u8(45);
                encode_register(encoder, *out)?;
                encoder.u8(from.map_or(0, vizier_rules::HistoryZone::tag));
                encoder.u8(to.map_or(0, vizier_rules::HistoryZone::tag));
            } else {
                encoder.u8(48);
                encode_register(encoder, *out)?;
                for tag in moves.tags() {
                    encoder.u8(tag);
                }
            }
            encoder.option(predicate.as_ref(), |encoder, predicate| {
                encode_predicate(encoder, predicate)
            })?;
            encode_registers(encoder, inputs)?;
        }
        Operation::AggregateObjects {
            out,
            objects,
            measure,
            reduction,
            maximum,
        } => {
            encoder.u8(42);
            encode_register(encoder, *out)?;
            encode_register(encoder, *objects)?;
            encoder.u8(measure.tag());
            if let Some(operand) = measure.operand() {
                encoder.u8(operand);
            }
            encoder.u8(reduction.tag());
            encoder.u16(*maximum);
        }
        Operation::ValidateTarget {
            target,
            target_spec,
        } => {
            encoder.u8(5);
            encode_register(encoder, *target)?;
            encoder.u32(*target_spec);
        }
        Operation::CalculateCost { out, base, payer } => {
            encoder.u8(6);
            encode_registers(encoder, &[*out, *base, *payer])?;
        }
        Operation::PayCost { out, cost, payer } => payment::encode(encoder, *out, cost, *payer)?,
        Operation::Choose {
            out,
            player,
            options,
            kind,
            continuation_slot,
            maximum,
        } => {
            encoder.u8(8);
            encode_registers(encoder, &[*out, *player, *options])?;
            encoder.u8(decision_tag(*kind));
            encoder.u16(*continuation_slot);
            encoder.u16(*maximum);
        }
        Operation::Capture { capture_tag, value } => {
            encoder.u8(9);
            encoder.u16(*capture_tag);
            encode_register(encoder, *value)?;
        }
        operation @ (Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::IntegerFunction { .. }
        | Operation::CheckedMultiply { .. }) => arithmetic::encode(encoder, operation)?,
        Operation::AsTarget { out, input } => encode_as_target(encoder, *out, *input)?,
        Operation::ProposeEvent { kind, inputs } => encode_proposal(encoder, *kind, inputs)?,
        Operation::ProposeEventWithResult { out, kind, inputs } => {
            encode_result_proposal(encoder, *out, *kind, inputs)?;
        }
        Operation::ProposeZoneMoveThen { inputs, operations } => {
            encoder.u8(35);
            encode_registers(encoder, inputs)?;
            encode_operations(encoder, operations, depth + 1)?;
        }
        Operation::ReplaceDamage {
            proposal,
            new_amount,
        } => {
            encoder.u8(12);
            encode_registers(encoder, &[*proposal, *new_amount])?;
        }
        Operation::NativeCall {
            operation_id,
            inputs,
            output,
            item_bound,
        } => {
            encoder.u8(13);
            encoder.u32(*operation_id);
            encode_registers(encoder, inputs)?;
            encoder.option(output.as_ref(), |encoder, value| {
                encode_register(encoder, *value)
            })?;
            encoder.u16(*item_bound);
        }
        Operation::ApplyAction {
            kind,
            inputs,
            continuation_slot,
            item_bound,
        } => {
            encoder.u8(18);
            kind.encode(encoder);
            encode_registers(encoder, inputs)?;
            encoder.option(continuation_slot.as_ref(), |encoder, slot| {
                encoder.u16(*slot);
                Ok(())
            })?;
            encoder.u16(*item_bound);
        }
        Operation::EmitContribution { kind, inputs } => {
            encoder.u8(22);
            kind.encode(encoder);
            encode_registers(encoder, inputs)?;
        }
        Operation::EmitSpellCostAdjustment {
            payer,
            predicate,
            inputs,
            amount,
            increase,
        } => {
            encoder.u8(43);
            encoder.u8(payer.tag());
            encoder.option(predicate.as_ref(), |encoder, predicate| {
                encode_predicate(encoder, predicate)
            })?;
            encode_registers(encoder, inputs)?;
            encoder.u32(*amount);
            encoder.bool(*increase);
        }
        Operation::EmitProhibition {
            act,
            predicate,
            inputs,
        } => {
            encoder.u8(46);
            let (act, players) = act.tags();
            encoder.u8(act);
            encoder.u8(players);
            encoder.option(predicate.as_ref(), |encoder, predicate| {
                encode_predicate(encoder, predicate)
            })?;
            encode_registers(encoder, inputs)?;
        }
        Operation::ChangeSpell {
            inputs,
            next,
            changes,
        } => {
            encoder.u8(50);
            encode_registers(encoder, inputs)?;
            encode_next_spell(encoder, next.as_ref())?;
            encode_spell_changes(encoder, changes)?;
        }
        Operation::EmitPlayPermission {
            permission,
            predicate,
            inputs,
        } => {
            encoder.u8(47);
            for tag in permission.tags() {
                encoder.u8(tag);
            }
            encoder.option(predicate.as_ref(), |encoder, predicate| {
                encode_predicate(encoder, predicate)
            })?;
            encode_registers(encoder, inputs)?;
        }
        Operation::EmitGraveyardExile {
            predicate,
            inputs,
            cards_only,
            from_battlefield,
            counters,
        } => {
            encoder.u8(51);
            encoder.option(predicate.as_ref(), |encoder, predicate| {
                encode_predicate(encoder, predicate)
            })?;
            encode_registers(encoder, inputs)?;
            encoder.bool(*cards_only);
            rule_operands::encode_exile_arrival(encoder, *from_battlefield, *counters);
        }
        Operation::EmitDamageRule { rule } => {
            encoder.u8(49);
            rule_operands::encode_damage_rule(encoder, rule)?;
        }
        Operation::EmitProtection { quality, inputs } => {
            encoder.u8(44);
            encode_predicate(encoder, quality)?;
            encode_registers(encoder, inputs)?;
        }
        Operation::EmitRestriction { kind, inputs } => {
            encoder.u8(23);
            encoder.u8(kind.tag());
            encode_registers(encoder, inputs)?;
        }
        Operation::If {
            condition,
            then_operations,
            else_operations,
        } => {
            encoder.u8(14);
            encode_register(encoder, *condition)?;
            encode_operations(encoder, then_operations, depth + 1)?;
            encode_operations(encoder, else_operations, depth + 1)?;
        }
        Operation::ForEach {
            collection,
            item,
            maximum,
            authority,
            operations,
        } => {
            encoder.u8(15);
            encode_registers(encoder, &[*collection, *item])?;
            encoder.u16(*maximum);
            encoder.u8(iteration_authority_tag(*authority));
            encode_operations(encoder, operations, depth + 1)?;
        }
        operation @ Operation::Simultaneous { .. } => {
            encode_simultaneous(encoder, operation, depth)?;
        }
        Operation::Return => encoder.u8(16),
        Operation::Fail { code } => {
            encoder.u8(17);
            encoder.u16(*code);
        }
    }
    Ok(())
}

fn encode_result_proposal<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    out: Register,
    kind: ProposalKind,
    inputs: &[Register],
) -> Result<(), E> {
    encoder.u8(31);
    encode_registers(encoder, &[out])?;
    encoder.u8(proposal_kind_tag(kind));
    encode_registers(encoder, inputs)
}

fn encode_proposal<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    kind: ProposalKind,
    inputs: &[Register],
) -> Result<(), E> {
    encoder.u8(11);
    encoder.u8(proposal_kind_tag(kind));
    encode_registers(encoder, inputs)
}

fn encode_schedule_boundary_constant<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    out: Register,
    value: ScheduleBoundaryKind,
) -> Result<(), E> {
    encoder.u8(28);
    encode_register(encoder, out)?;
    encoder.u8(schedule_boundary_kind_tag(value));
    Ok(())
}

fn encode_subtype_constant<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    out: Register,
    value: &str,
) -> Result<(), E> {
    encoder.u8(29);
    encode_register(encoder, out)?;
    encoder.string(value)
}

fn encode_simultaneous<Q: Leaf<E>, A: Leaf<E> + ProgramAction, C: Leaf<E>, E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    operation: &Operation<Q, A, C>,
    depth: usize,
) -> Result<(), E> {
    let Operation::Simultaneous {
        maximum,
        operations,
    } = operation
    else {
        unreachable!("simultaneous encoder")
    };
    encoder.u8(30);
    encoder.u16(*maximum);
    encode_operations(encoder, operations, depth + 1)
}

fn encode_as_target<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    out: Register,
    input: Register,
) -> Result<(), E> {
    encoder.u8(27);
    encode_registers(encoder, &[out, input])
}

/// # Errors
/// As [`decode_program`]; `depth` counts enclosing blocks.
pub fn decode_operation<Q: Leaf<E>, A: Leaf<E> + ProgramAction, C: Leaf<E>, E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
    depth: usize,
) -> Result<Operation<Q, A, C>, E> {
    let tag = decoder.u8()?;
    if let Some(operation) = rule_operands::decode(decoder, tag)? {
        return Ok(operation);
    }
    if let Some(operation) = arithmetic::decode(decoder, tag)? {
        return Ok(operation);
    }
    Ok(match tag {
        1 => Operation::ConstInt {
            out: decode_register(decoder)?,
            value: decoder.i64()?,
        },
        19 => Operation::ConstBool {
            out: decode_register(decoder)?,
            value: decoder.bool()?,
        },
        20 => Operation::ConstDuration {
            out: decode_register(decoder)?,
            value: decode_duration_kind(decoder)?,
        },
        28 => Operation::ConstScheduleBoundary {
            out: decode_register(decoder)?,
            value: decode_schedule_boundary_kind(decoder.u8()?)?,
        },
        29 => Operation::ConstSubtype {
            out: decode_register(decoder)?,
            value: decoder.string()?,
        },
        2 => Operation::LoadCapture {
            out: decode_register(decoder)?,
            capture_tag: decoder.u16()?,
        },
        3 => Operation::Query {
            out: decode_register(decoder)?,
            kind: Q::decode(decoder)?,
            inputs: decoder.vec(decode_register)?,
        },
        21 => Operation::ResolveRegion {
            out: decode_register(decoder)?,
            kind: decode_region_kind(decoder.u8()?)?,
            owner: decoder.option(decode_register)?,
        },
        4 => Operation::Select {
            out: decode_register(decoder)?,
            selector: decode_selector(decoder.u8()?)?,
            inputs: decoder.vec(decode_register)?,
            maximum: decoder.u16()?,
        },
        58 => Operation::SelectEntering {
            out: decode_register(decoder)?,
            objects: decode_register(decoder)?,
            predicate: decode_predicate(decoder)?,
            inputs: decoder.vec(decode_register)?,
            maximum: decoder.u16()?,
            owners_control: decoder.bool()?,
        },
        41 => Operation::SelectMatching {
            out: decode_register(decoder)?,
            objects: decode_register(decoder)?,
            predicate: decode_predicate(decoder)?,
            inputs: decoder.vec(decode_register)?,
            maximum: decoder.u16()?,
        },
        42 => {
            let out = decode_register(decoder)?;
            let objects = decode_register(decoder)?;
            let tag = decoder.u8()?;
            let measure = if tag == vizier_rules::COUNTERS_MEASURE_TAG {
                let kind = decoder.u8()?;
                vizier_rules::ObjectMeasure::Counters(match kind {
                    0 => None,
                    _ => Some(
                        vizier_rules::CounterKind::from_runtime_tag(i64::from(kind))
                            .ok_or_else(|| unknown::<E>("counter_kind", kind))?,
                    ),
                })
            } else {
                vizier_rules::ObjectMeasure::from_tag(tag)
                    .ok_or_else(|| unknown::<E>("object_number", tag))?
            };
            let tag = decoder.u8()?;
            let reduction = vizier_rules::ObjectReduction::from_tag(tag)
                .ok_or_else(|| unknown::<E>("object_reduction", tag))?;
            Operation::AggregateObjects {
                out,
                objects,
                measure,
                reduction,
                maximum: decoder.u16()?,
            }
        }
        45 => Operation::CountMoves {
            out: decode_register(decoder)?,
            moves: vizier_rules::HistoryMoveQuery::moves(
                decode_history_zone(decoder)?,
                decode_history_zone(decoder)?,
            ),
            predicate: decoder.option(decode_predicate)?,
            inputs: decoder.vec(decode_register)?,
        },
        48 => {
            let out = decode_register(decoder)?;
            let mut tags = [0; 6];
            for tag in &mut tags {
                *tag = decoder.u8()?;
            }
            // A plain count of moves has one encoding, operation 45.
            let moves = vizier_rules::HistoryMoveQuery::from_tags(tags)
                .filter(|moves| moves.plain_moves().is_none())
                .ok_or_else(|| unknown::<E>("history_query", tags[0]))?;
            Operation::CountMoves {
                out,
                moves,
                predicate: decoder.option(decode_predicate)?,
                inputs: decoder.vec(decode_register)?,
            }
        }
        55 => Operation::ChooseOutsideCard {
            player: decode_register(decoder)?,
            predicate: decode_predicate(decoder)?,
            inputs: decoder.vec(decode_register)?,
            also: decoder.option(decode_register)?,
            top_of_library: decoder.bool()?,
            reveal: decoder.bool()?,
            continuation_slot: decoder.u16()?,
        },
        5 => Operation::ValidateTarget {
            target: decode_register(decoder)?,
            target_spec: decoder.u32()?,
        },
        6 => {
            let [out, base, payer] = decode_register_array(decoder)?;
            Operation::CalculateCost { out, base, payer }
        }
        7 => payment::decode(decoder, false)?,
        payment::MANDATORY => payment::decode(decoder, true)?,
        payment::OF_OBJECT => payment::decode_of_object(decoder)?,
        payment::ANY_AMOUNT => payment::decode_any_amount(decoder)?,
        payment::REPEATED => payment::decode_repeated(decoder)?,
        8 => {
            let [out, player, options] = decode_register_array(decoder)?;
            Operation::Choose {
                out,
                player,
                options,
                kind: decode_decision(decoder.u8()?)?,
                continuation_slot: decoder.u16()?,
                maximum: decoder.u16()?,
            }
        }
        9 => Operation::Capture {
            capture_tag: decoder.u16()?,
            value: decode_register(decoder)?,
        },
        27 => {
            let values = decoder.vec(decode_register)?;
            let [out, input]: [Register; 2] = values
                .try_into()
                .map_err(|_| E::from(CodecError::InvalidReference))?;
            Operation::AsTarget { out, input }
        }
        11 => Operation::ProposeEvent {
            kind: decode_proposal_kind(decoder.u8()?)?,
            inputs: decoder.vec(decode_register)?,
        },
        31 => {
            let values = decoder.vec(decode_register)?;
            let [out]: [Register; 1] = values
                .try_into()
                .map_err(|_| E::from(CodecError::InvalidReference))?;
            Operation::ProposeEventWithResult {
                out,
                kind: decode_proposal_kind(decoder.u8()?)?,
                inputs: decoder.vec(decode_register)?,
            }
        }
        35 => Operation::ProposeZoneMoveThen {
            inputs: decoder.vec(decode_register)?,
            operations: decode_operations::<Q, A, C, E>(decoder, depth + 1)?,
        },
        12 => {
            let values = decoder.vec(decode_register)?;
            let [proposal, new_amount]: [Register; 2] = values
                .try_into()
                .map_err(|_| E::from(CodecError::InvalidReference))?;
            Operation::ReplaceDamage {
                proposal,
                new_amount,
            }
        }
        13 => Operation::NativeCall {
            operation_id: decoder.u32()?,
            inputs: decoder.vec(decode_register)?,
            output: decoder.option(decode_register)?,
            item_bound: decoder.u16()?,
        },
        18 => Operation::ApplyAction {
            kind: A::decode(decoder)?,
            inputs: decoder.vec(decode_register)?,
            continuation_slot: decoder.option(Decoder::u16)?,
            item_bound: decoder.u16()?,
        },
        22 => Operation::EmitContribution {
            kind: C::decode(decoder)?,
            inputs: decoder.vec(decode_register)?,
        },
        43 => {
            let tag = decoder.u8()?;
            Operation::EmitSpellCostAdjustment {
                payer: vizier_rules::SpellCostPayer::from_tag(tag)
                    .ok_or_else(|| unknown::<E>("spell_cost_payer", tag))?,
                predicate: decoder.option(decode_predicate)?,
                inputs: decoder.vec(decode_register)?,
                amount: decoder.u32()?,
                increase: decoder.bool()?,
            }
        }
        46 => {
            let act = decoder.u8()?;
            let players = decoder.u8()?;
            Operation::EmitProhibition {
                act: vizier_rules::ProhibitedAct::from_tags(act, players)
                    .ok_or_else(|| unknown::<E>("prohibited_act", act))?,
                predicate: decoder.option(decode_predicate)?,
                inputs: decoder.vec(decode_register)?,
            }
        }
        50 => Operation::ChangeSpell {
            inputs: decoder.vec(decode_register)?,
            next: decode_next_spell(decoder)?,
            changes: decoder.vec(decode_spell_change)?,
        },
        47 => {
            let tags = [
                decoder.u8()?,
                decoder.u8()?,
                decoder.u8()?,
                decoder.u8()?,
                decoder.u8()?,
            ];
            Operation::EmitPlayPermission {
                permission: vizier_rules::PlayPermission::from_tags(tags)
                    .ok_or_else(|| unknown::<E>("play_permission", tags[0]))?,
                predicate: decoder.option(decode_predicate)?,
                inputs: decoder.vec(decode_register)?,
            }
        }
        44 => Operation::EmitProtection {
            quality: decode_predicate(decoder)?,
            inputs: decoder.vec(decode_register)?,
        },
        23 => Operation::EmitRestriction {
            kind: decode_restriction_kind(decoder.u8()?)?,
            inputs: decoder.vec(decode_register)?,
        },
        14 => Operation::If {
            condition: decode_register(decoder)?,
            then_operations: decode_operations::<Q, A, C, E>(decoder, depth + 1)?,
            else_operations: decode_operations::<Q, A, C, E>(decoder, depth + 1)?,
        },
        15 => {
            let values = decoder.vec(decode_register)?;
            let [collection, item]: [Register; 2] = values
                .try_into()
                .map_err(|_| E::from(CodecError::InvalidReference))?;
            Operation::ForEach {
                collection,
                item,
                maximum: decoder.u16()?,
                authority: decode_iteration_authority(decoder.u8()?)?,
                operations: decode_operations::<Q, A, C, E>(decoder, depth + 1)?,
            }
        }
        30 => Operation::Simultaneous {
            maximum: decoder.u16()?,
            operations: decode_operations::<Q, A, C, E>(decoder, depth + 1)?,
        },
        16 => Operation::Return,
        17 => Operation::Fail {
            code: decoder.u16()?,
        },
        tag => return Err(unknown("operation", tag)),
    })
}

const fn region_kind_tag(value: RegionKind) -> u8 {
    match value {
        RegionKind::Library => 1,
        RegionKind::Hand => 2,
        RegionKind::Graveyard => 3,
        RegionKind::Battlefield => 4,
        RegionKind::Stack => 5,
        RegionKind::Exile => 6,
        RegionKind::Command => 7,
        RegionKind::Ante => 8,
    }
}

fn decode_region_kind(tag: u8) -> Result<RegionKind, CodecError> {
    Ok(match tag {
        1 => RegionKind::Library,
        2 => RegionKind::Hand,
        3 => RegionKind::Graveyard,
        4 => RegionKind::Battlefield,
        5 => RegionKind::Stack,
        6 => RegionKind::Exile,
        7 => RegionKind::Command,
        8 => RegionKind::Ante,
        _ => return Err(unknown("region_kind", tag)),
    })
}

#[cfg(test)]
#[path = "program_tests.rs"]
mod tests;
