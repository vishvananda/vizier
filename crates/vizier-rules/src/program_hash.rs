//! Canonical structural program traversal, preserving the established Magic bytes.
//! Query and contribution encodings belong to the selected game vocabulary.
use crate::{OperationIr as Operation, ProgramAction, ProgramIr as Program, ProgramKind, Register};
use vizier_core::{CanonicalEncode, CanonicalHasher};
fn hash_len(hash: &mut CanonicalHasher, length: usize) {
    hash.u64(length as u64);
}
#[path = "program_hash_kinds.rs"]
mod ir;
pub use ir::*;

pub fn hash_programs<
    'a,
    Q: Copy + CanonicalEncode + 'a,
    A: ProgramAction + 'a,
    C: Copy + CanonicalEncode + 'a,
>(
    hash: &mut CanonicalHasher,
    programs: impl IntoIterator<Item = &'a Program<Q, A, C>, IntoIter: ExactSizeIterator>,
) {
    let programs = programs.into_iter();
    hash_len(hash, programs.len());
    for program in programs {
        hash.u32(u32::from(program.version));
        hash.u32(u32::from(program.continuation_version));
        hash_program_kind(hash, program.kind);
        hash_registers(hash, &program.parameters);
        hash_len(hash, program.captures.len());
        for capture in &program.captures {
            hash.u32(u32::from(capture.tag));
            hash_capture_kind(hash, capture.kind);
            hash_value_type(hash, capture.value_type);
        }
        hash_len(hash, program.required_capabilities.len());
        for capability in &program.required_capabilities {
            hash_capability(hash, *capability);
        }
        hash_operations(hash, &program.operations);
    }
}

pub fn hash_operations<Q: Copy + CanonicalEncode, A: ProgramAction, C: Copy + CanonicalEncode>(
    hash: &mut CanonicalHasher,
    operations: &[Operation<Q, A, C>],
) {
    hash_len(hash, operations.len());
    for operation in operations {
        hash_operation(hash, operation);
    }
}

pub fn hash_operation<Q: Copy + CanonicalEncode, A: ProgramAction, C: Copy + CanonicalEncode>(
    hash: &mut CanonicalHasher,
    operation: &Operation<Q, A, C>,
) {
    match operation {
        Operation::ConstInt { out, value } => {
            hash.tag(1);
            hash_register(hash, *out);
            hash.i64(*value);
        }
        Operation::ConstBool { out, value } => {
            hash.tag(19);
            hash_register(hash, *out);
            hash.bool(*value);
        }
        Operation::ConstDuration { out, value } => {
            hash.tag(20);
            hash_register(hash, *out);
            hash_duration_kind(hash, value);
        }
        Operation::ConstScheduleBoundary { out, value } => {
            hash.tag(28);
            hash_register(hash, *out);
            hash_schedule_boundary_kind(hash, *value);
        }
        Operation::ConstSubtype { out, value } => hash_subtype_constant(hash, *out, value),
        operation @ (Operation::ConstEntryValueDomain { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }) => ir::hash_rule_operand(hash, operation),
        Operation::LoadCapture { out, capture_tag } => {
            hash.tag(2);
            hash_register(hash, *out);
            hash.u32(u32::from(*capture_tag));
        }
        Operation::Query { out, kind, inputs } => {
            hash.tag(3);
            hash_register(hash, *out);
            hash_query_kind(hash, *kind);
            hash_registers(hash, inputs);
        }
        Operation::ResolveRegion { out, kind, owner } => {
            hash.tag(21);
            hash_register(hash, *out);
            hash_region_kind(hash, *kind);
            hash_option_register(hash, *owner);
        }
        Operation::Select {
            out,
            selector,
            inputs,
            maximum,
        } => {
            hash.tag(4);
            hash_register(hash, *out);
            hash_selector_kind(hash, *selector);
            hash_registers(hash, inputs);
            hash.u32(u32::from(*maximum));
        }
        Operation::ValidateTarget {
            target,
            target_spec,
        } => {
            hash.tag(5);
            hash_register(hash, *target);
            hash.u32(*target_spec);
        }
        Operation::CalculateCost { out, base, payer } => {
            hash.tag(6);
            hash_registers(hash, &[*out, *base, *payer]);
        }
        Operation::PayCost { out, cost, payer } => {
            hash.tag(7);
            hash_registers(hash, &[*out, *cost, *payer]);
        }
        Operation::Choose {
            out,
            player,
            options,
            kind,
            continuation_slot,
            maximum,
        } => {
            hash.tag(8);
            hash_registers(hash, &[*out, *player, *options]);
            hash_decision_kind(hash, *kind);
            hash.u32(u32::from(*continuation_slot));
            hash.u32(u32::from(*maximum));
        }
        Operation::Capture { capture_tag, value } => {
            hash.tag(9);
            hash.u32(u32::from(*capture_tag));
            hash_register(hash, *value);
        }
        operation @ (Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::CheckedMultiply { .. }) => hash_checked_arithmetic(hash, operation),
        Operation::AsTarget { out, input } => hash_as_target(hash, *out, *input),
        Operation::ProposeEvent { kind, inputs } => {
            hash.tag(11);
            hash_proposal_kind(hash, *kind);
            hash_registers(hash, inputs);
        }
        Operation::ProposeEventWithResult { out, kind, inputs } => {
            hash_result_proposal(hash, *out, *kind, inputs);
        }
        Operation::ProposeZoneMoveThen { inputs, operations } => {
            hash.tag(35);
            hash_registers(hash, inputs);
            hash_operations(hash, operations);
        }
        Operation::ReplaceDamage {
            proposal,
            new_amount,
        } => {
            hash.tag(12);
            hash_registers(hash, &[*proposal, *new_amount]);
        }
        Operation::NativeCall {
            operation_id,
            inputs,
            output,
            item_bound,
        } => {
            hash.tag(13);
            hash.u32(*operation_id);
            hash_registers(hash, inputs);
            hash_option_register(hash, *output);
            hash.u32(u32::from(*item_bound));
        }
        Operation::ApplyAction {
            kind,
            inputs,
            continuation_slot,
            item_bound,
        } => {
            hash.tag(18);
            hash_action_kind(hash, *kind);
            hash_registers(hash, inputs);
            match continuation_slot {
                Some(slot) => {
                    hash.bool(true);
                    hash.u32(u32::from(*slot));
                }
                None => hash.bool(false),
            }
            hash.u32(u32::from(*item_bound));
        }
        Operation::EmitContribution { kind, inputs } => {
            hash.tag(22);
            hash_contribution_kind(hash, *kind);
            hash_registers(hash, inputs);
        }
        Operation::EmitRestriction { kind, inputs } => {
            hash.tag(23);
            hash_restriction_kind(hash, *kind);
            hash_registers(hash, inputs);
        }
        Operation::If {
            condition,
            then_operations,
            else_operations,
        } => {
            hash.tag(14);
            hash_register(hash, *condition);
            hash_operations(hash, then_operations);
            hash_operations(hash, else_operations);
        }
        Operation::ForEach {
            collection,
            item,
            maximum,
            authority,
            operations,
        } => {
            hash.tag(15);
            hash_registers(hash, &[*collection, *item]);
            hash.u32(u32::from(*maximum));
            hash_iteration_authority(hash, *authority);
            hash_operations(hash, operations);
        }
        operation @ Operation::Simultaneous { .. } => hash_simultaneous(hash, operation),
        Operation::Return => hash.tag(16),
        Operation::Fail { code } => {
            hash.tag(17);
            hash.u32(u32::from(*code));
        }
    }
}

fn hash_checked_arithmetic<
    Q: Copy + CanonicalEncode,
    A: ProgramAction,
    C: Copy + CanonicalEncode,
>(
    hash: &mut CanonicalHasher,
    operation: &Operation<Q, A, C>,
) {
    match operation {
        Operation::CheckedSubtractFloorZero { out, left, right } => {
            hash.tag(10);
            hash_registers(hash, &[*out, *left, *right]);
        }
        Operation::CompareInt {
            out,
            left,
            right,
            comparison,
        } => {
            hash.tag(24);
            hash_registers(hash, &[*out, *left, *right]);
            hash.tag(comparison.tag());
        }
        Operation::CheckedDivide {
            out,
            dividend,
            divisor,
            rounding,
        } => {
            hash.tag(25);
            hash_registers(hash, &[*out, *dividend, *divisor]);
            hash.tag(rounding.tag());
        }
        Operation::CheckedNegate { out, input } => {
            hash.tag(26);
            hash_registers(hash, &[*out, *input]);
        }
        Operation::CheckedMultiply { out, left, right } => {
            hash.tag(32);
            hash_registers(hash, &[*out, *left, *right]);
        }
        Operation::CheckedAdd { out, left, right } => {
            hash.tag(33);
            hash_registers(hash, &[*out, *left, *right]);
        }
        Operation::CheckedSubtract { out, left, right } => {
            hash.tag(34);
            hash_registers(hash, &[*out, *left, *right]);
        }
        _ => unreachable!("checked arithmetic dispatcher only accepts arithmetic operations"),
    }
}

fn hash_result_proposal(
    hash: &mut CanonicalHasher,
    out: Register,
    kind: crate::ProposalKind,
    inputs: &[Register],
) {
    hash.tag(31);
    hash_register(hash, out);
    hash_proposal_kind(hash, kind);
    hash_registers(hash, inputs);
}

fn hash_subtype_constant(hash: &mut CanonicalHasher, out: Register, value: &str) {
    hash.tag(29);
    hash_register(hash, out);
    hash.bytes(value.as_bytes());
}

fn hash_simultaneous<Q: Copy + CanonicalEncode, A: ProgramAction, C: Copy + CanonicalEncode>(
    hash: &mut CanonicalHasher,
    operation: &Operation<Q, A, C>,
) {
    let Operation::Simultaneous {
        maximum,
        operations,
    } = operation
    else {
        unreachable!("simultaneous hasher")
    };
    hash.tag(30);
    hash.u32(u32::from(*maximum));
    hash_operations(hash, operations);
}

fn hash_as_target(hash: &mut CanonicalHasher, out: Register, input: Register) {
    hash.tag(27);
    hash_registers(hash, &[out, input]);
}

#[path = "program_hash_registers.rs"]
mod static_helpers;
#[allow(
    clippy::wildcard_imports,
    reason = "the private hashing shard preserves established module entry points"
)]
pub use static_helpers::*;

impl CanonicalEncode for crate::QueryKind {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.tag(self.tag());
    }
}
impl CanonicalEncode for crate::ContributionKind {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.tag(self.tag());
    }
}
