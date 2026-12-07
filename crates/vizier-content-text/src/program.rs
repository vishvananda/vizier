//! Common IR construction used by game-owned lowering passes.
use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, CapabilityIr as Capability, IR_VERSION, OperationIr as Operation,
    Program, ProgramIr, ProgramKind, ProposalKind, Register, ValueType,
};

/// A scalar supplied by an authored constant or an invocation parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntegerOperand {
    Constant(i64),
    Parameter,
}

/// Lower one counted draw for a player supplied by the invocation. A target
/// spec adds target validation; `None` leaves recipient binding to the caller.
/// The caller owns game-specific amount validation and must verify the program
/// against its frozen ruleset before admission.
#[must_use]
pub fn draw_program(amount: IntegerOperand, target_spec: Option<u32>) -> Program {
    draw_program_for(amount, target_spec)
}

/// Lower a draw into game-owned query and action vocabularies. The generated
/// instructions contain neither queries nor actions; this shares the same construction with Magic.
#[must_use]
pub fn draw_program_for<Q, A: Ord, C>(
    amount: IntegerOperand,
    target_spec: Option<u32>,
) -> ProgramIr<Q, A, C> {
    let player = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    let mut parameters = vec![player];
    let mut operations = Vec::new();
    let mut required_capabilities = BTreeSet::from([Capability::DrawProposal]);
    if let Some(target_spec) = target_spec {
        required_capabilities.insert(Capability::TargetValidation);
        operations.push(Operation::ValidateTarget {
            target: player,
            target_spec,
        });
    }
    if amount == IntegerOperand::Parameter {
        parameters.push(count);
    }
    operations.extend(draw_operations(player, count, amount));
    operations.push(Operation::Return);
    ProgramIr {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities,
        operations,
    }
}

/// Emit a draw fragment using the caller's register allocation. Parameter
/// amounts must already be bound; constant amounts define the count register.
/// The enclosing program owns capability declaration and verification.
#[must_use]
pub fn draw_operations<Q, A, C>(
    player: Register,
    count: Register,
    amount: IntegerOperand,
) -> Vec<Operation<Q, A, C>> {
    player_amount_operations(player, count, amount, ProposalKind::Draw)
}

/// Emit a signed life change. The surrounding program binds the player and
/// any parameter amount.
#[must_use]
pub fn life_change_operations<Q, A, C>(
    player: Register,
    amount_register: Register,
    amount: IntegerOperand,
) -> Vec<Operation<Q, A, C>> {
    player_amount_operations(player, amount_register, amount, ProposalKind::LifeChange)
}

fn player_amount_operations<Q, A, C>(
    player: Register,
    amount_register: Register,
    amount: IntegerOperand,
    proposal: ProposalKind,
) -> Vec<Operation<Q, A, C>> {
    let mut operations = Vec::new();
    if let IntegerOperand::Constant(value) = amount {
        operations.push(Operation::ConstInt {
            out: amount_register,
            value,
        });
    }
    operations.push(Operation::ProposeEvent {
        kind: proposal,
        inputs: vec![player, amount_register],
    });
    operations
}
