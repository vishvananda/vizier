use std::collections::{BTreeMap, BTreeSet};

use crate::work_price;
use crate::{
    ActionKind, ActionSuspension, CONTINUATION_VERSION, CapabilityIr as Capability, CaptureKind,
    DecisionKind, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, OperationIr as Operation,
    ProgramAction, ProgramContribution, ProgramIr as Program, ProgramKind, ProgramQuery,
    ProposalKind, QueryKind, RegionKind, Register, RestrictionKind, ValueType,
};

pub const MAXIMUM_OPERATION_DEPTH: usize = 64;

#[path = "verify_error.rs"]
mod error;

#[path = "verify_operands.rs"]
mod operands;
use operands::{define, require_contract_inputs, require_inputs, require_output, require_type};

pub use error::{VerificationError, VerificationErrorKind};

#[path = "verify_constant.rs"]
mod constant;
use constant::{reject_rule_metadata_input, verify_constant};

pub type NativeSignature = NativeSignatureIr<ActionKind>;
pub type NativeRegistry = NativeRegistryIr<ActionKind>;

impl<A> Default for NativeRegistryIr<A> {
    fn default() -> Self {
        Self {
            operations: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeSignatureIr<A> {
    pub inputs: Vec<ValueType>,
    pub output: Option<ValueType>,
    pub capability: Capability<A>,
    pub required_capabilities: BTreeSet<Capability<A>>,
    pub semantic_version: u32,
    pub provenance: String,
    pub allowed_program_kinds: BTreeSet<ProgramKind>,
    pub allowed_queries: BTreeSet<QueryKind>,
    pub allowed_proposals: BTreeSet<ProposalKind>,
    pub visibility: NativeVisibility,
    pub suspension: NativeSuspension,
    pub base_work: u64,
    pub per_item_work: u64,
    pub codec_version: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NativeVisibility {
    PublicOnly,
    ControllerPrivate,
    RulesAuthority,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NativeSuspension {
    Never,
    TypedContinuation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeRegistryIr<A> {
    operations: BTreeMap<u32, NativeSignatureIr<A>>,
}

impl<A> NativeRegistryIr<A> {
    /// Registers one reusable native mechanic operation.
    ///
    /// # Errors
    ///
    /// Returns an error when the numeric operation ID is already registered.
    pub fn register(
        &mut self,
        operation_id: u32,
        signature: NativeSignatureIr<A>,
    ) -> Result<(), VerificationError> {
        if self.operations.contains_key(&operation_id) {
            return Err(VerificationError::new(
                VerificationErrorKind::DuplicateNativeOperation,
                format!("native operation {operation_id} is already registered"),
            ));
        }
        self.operations.insert(operation_id, signature);
        Ok(())
    }

    #[must_use]
    pub fn get(&self, operation_id: u32) -> Option<&NativeSignatureIr<A>> {
        self.operations.get(&operation_id)
    }

    pub fn iter(&self) -> impl Iterator<Item = (u32, &NativeSignatureIr<A>)> {
        self.operations
            .iter()
            .map(|(operation_id, signature)| (*operation_id, signature))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerificationReport {
    pub worst_case_work: u64,
    pub register_count: usize,
    pub continuation_count: usize,
}

/// Verifies types, capabilities, scopes, suspension slots, native signatures,
/// proposal permissions, and deterministic worst-case work.
///
/// # Errors
///
/// Returns the first stable verification error for an invalid program.
pub fn verify<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    program: &Program<Q, A, C>,
    native_registry: &NativeRegistryIr<A>,
) -> Result<VerificationReport, VerificationError> {
    if program.version != A::IR_VERSION {
        return Err(VerificationError::new(
            VerificationErrorKind::UnsupportedIrVersion,
            format!("IR version {} is not supported", program.version),
        ));
    }
    if program.continuation_version != CONTINUATION_VERSION {
        return Err(VerificationError::new(
            VerificationErrorKind::UnsupportedContinuationVersion,
            format!(
                "continuation version {} is not supported",
                program.continuation_version
            ),
        ));
    }

    let mut registers = BTreeMap::new();
    for parameter in &program.parameters {
        reject_rule_metadata_input(parameter.value_type)?;
        define(&mut registers, *parameter)?;
    }
    let mut capture_tags = BTreeSet::new();
    for capture in &program.captures {
        reject_rule_metadata_input(capture.value_type)?;
        if capture.tag == super::DAMAGE_SOURCE_CAPTURE
            && (capture.value_type != ValueType::Object
                || capture.kind != super::CaptureKind::SourceAtCreation
                || !matches!(
                    program.kind,
                    ProgramKind::Resolution | ProgramKind::TriggerResolution
                ))
        {
            return Err(VerificationError::new(
                VerificationErrorKind::CaptureTimeMismatch,
                "damage source capture requires an object information reference in a resolution program",
            ));
        }
        if !capture_tags.insert(capture.tag) {
            return Err(VerificationError::new(
                VerificationErrorKind::DuplicateCapture,
                format!("capture tag {} is duplicated", capture.tag),
            ));
        }
        if !capture_allowed(program.kind, capture.kind) {
            return Err(VerificationError::new(
                VerificationErrorKind::CaptureTimeMismatch,
                format!(
                    "capture {:?} is unavailable to {:?} programs",
                    capture.kind, program.kind
                ),
            ));
        }
    }

    let mut state = VerifyState {
        program,
        native_registry,
        used_capabilities: BTreeSet::new(),
        continuations: BTreeSet::new(),
        maximum_registers: registers.len(),
    };
    let (work, flow) = verify_operations(&program.operations, &mut registers, &mut state, 0)?;
    if flow != Flow::Terminated {
        return Err(VerificationError::new(
            VerificationErrorKind::MissingTerminator,
            "every program path must end in Return or Fail",
        ));
    }
    if state.used_capabilities != program.required_capabilities {
        return Err(VerificationError::new(
            VerificationErrorKind::CapabilityMismatch,
            format!(
                "declared {:?}, used {:?}",
                program.required_capabilities, state.used_capabilities
            ),
        ));
    }
    Ok(VerificationReport {
        worst_case_work: work,
        register_count: state.maximum_registers,
        continuation_count: state.continuations.len(),
    })
}

struct VerifyState<'a, Q, A, C> {
    program: &'a Program<Q, A, C>,
    native_registry: &'a NativeRegistryIr<A>,
    used_capabilities: BTreeSet<Capability<A>>,
    continuations: BTreeSet<u16>,
    maximum_registers: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    Continues,
    Terminated,
}

fn verify_operations<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    operations: &[Operation<Q, A, C>],
    registers: &mut BTreeMap<u16, ValueType>,
    state: &mut VerifyState<'_, Q, A, C>,
    depth: usize,
) -> Result<(u64, Flow), VerificationError> {
    if depth > MAXIMUM_OPERATION_DEPTH {
        return Err(VerificationError::new(
            VerificationErrorKind::OperationDepthExceeded,
            format!("operation depth exceeds {MAXIMUM_OPERATION_DEPTH}"),
        ));
    }
    let mut work = 0_u64;
    let mut flow = Flow::Continues;
    for operation in operations {
        if flow == Flow::Terminated {
            return Err(VerificationError::new(
                VerificationErrorKind::OperationAfterTerminator,
                "Return and Fail must be the last operation on their path",
            ));
        }
        let (operation_work, operation_flow) =
            verify_operation(operation, registers, state, depth)?;
        work = work.checked_add(operation_work).ok_or_else(|| {
            VerificationError::new(VerificationErrorKind::WorkOverflow, "work charge overflow")
        })?;
        flow = operation_flow;
        state.maximum_registers = state.maximum_registers.max(registers.len());
    }
    Ok((work, flow))
}

fn verify_operation<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    operation: &Operation<Q, A, C>,
    registers: &mut BTreeMap<u16, ValueType>,
    state: &mut VerifyState<'_, Q, A, C>,
    depth: usize,
) -> Result<(u64, Flow), VerificationError> {
    match operation {
        operation @ (Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }
        | Operation::ConstSubtype { .. }) => constant::verify(operation, registers),
        Operation::LoadCapture { out, capture_tag } => {
            verify_load_capture(*out, *capture_tag, registers, state)
        }
        Operation::Query { out, kind, inputs } => {
            verify_query(*out, *kind, inputs, registers, &mut state.used_capabilities)
        }
        Operation::ResolveRegion { out, kind, owner } => {
            verify_region(*out, *kind, *owner, registers)?;
            state.used_capabilities.insert(Capability::RegionQuery);
            Ok((work_price::QUERY, Flow::Continues))
        }
        Operation::Select {
            out,
            inputs,
            maximum,
            selector,
        } => {
            check_bound(*maximum)?;
            let result = self::selector::verify_inputs(*selector, inputs, registers)?;
            require_output(*out, result, registers)?;
            state
                .used_capabilities
                .insert(Capability::CandidateSelection);
            if *selector == crate::SelectorKind::ObjectsInGraveyardsOfPlayers {
                state.used_capabilities.insert(Capability::RegionQuery);
            }
            Ok((
                work_price::selection(*selector, inputs.len(), *maximum)
                    .expect("bounded selection work cannot overflow"),
                Flow::Continues,
            ))
        }
        Operation::ValidateTarget { target, .. } => {
            verify_target(*target, registers)?;
            state.used_capabilities.insert(Capability::TargetValidation);
            Ok((work_price::TARGET_VALIDATION, Flow::Continues))
        }
        Operation::CalculateCost { out, base, payer } => {
            require_type(*base, ValueType::Cost, registers)?;
            require_type(*payer, ValueType::Player, registers)?;
            require_output(*out, ValueType::Cost, registers)?;
            state.used_capabilities.insert(Capability::CostCalculation);
            Ok((work_price::COST, Flow::Continues))
        }
        Operation::PayCost { out, cost, payer } => {
            require_type(*cost, ValueType::Cost, registers)?;
            require_type(*payer, ValueType::Player, registers)?;
            require_output(*out, ValueType::Payment, registers)?;
            state.used_capabilities.insert(Capability::CostPayment);
            Ok((work_price::COST, Flow::Continues))
        }
        Operation::Choose {
            out,
            player,
            options,
            continuation_slot,
            maximum,
            kind,
        } => {
            check_bound(*maximum)?;
            require_type(*player, ValueType::Player, registers)?;
            require_type(*options, ValueType::DecisionOptionSet, registers)?;
            require_output(*out, decision_result_type(*kind), registers)?;
            if !state.continuations.insert(*continuation_slot) {
                return Err(VerificationError::new(
                    VerificationErrorKind::DuplicateContinuation,
                    "continuation slot is duplicated",
                ));
            }
            state.used_capabilities.insert(Capability::PlayerDecision);
            Ok((
                work_price::bounded(work_price::CHOICE_BASE, 1, *maximum)
                    .expect("bounded choice work cannot overflow"),
                Flow::Continues,
            ))
        }
        Operation::Capture { capture_tag, value } => {
            verify_capture(*capture_tag, *value, registers, state)
        }
        Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::CheckedMultiply { .. } => verify_integer_operation(operation, registers),
        Operation::AsTarget { out, input } => verify_target_address(*out, *input, registers),
        Operation::ProposeEvent { kind, inputs } => {
            verify_proposal(None, *kind, inputs, registers, state)
        }
        Operation::ProposeEventWithResult { out, kind, inputs } => {
            verify_proposal(Some(*out), *kind, inputs, registers, state)
        }
        Operation::ProposeZoneMoveThen { inputs, operations } => {
            verify_zone_move_then(inputs, operations, registers, state, depth)
        }
        Operation::ReplaceDamage {
            proposal,
            new_amount,
        } => {
            if state.program.kind != ProgramKind::Replacement {
                return Err(VerificationError::new(
                    VerificationErrorKind::ReplacementOutsideReplacementProgram,
                    "ReplaceDamage requires a replacement program",
                ));
            }
            require_type(*proposal, ValueType::EventProposal, registers)?;
            require_type(*new_amount, ValueType::Int, registers)?;
            state.used_capabilities.insert(Capability::DamagePrevention);
            Ok((work_price::REPLACEMENT, Flow::Continues))
        }
        Operation::NativeCall {
            operation_id,
            inputs,
            output,
            item_bound,
        } => verify_native_call(
            *operation_id,
            inputs,
            *output,
            *item_bound,
            registers,
            state,
        ),
        Operation::ApplyAction {
            kind,
            inputs,
            continuation_slot,
            item_bound,
        } => verify_action(
            *kind,
            inputs,
            *continuation_slot,
            *item_bound,
            registers,
            state,
        ),
        Operation::EmitContribution { kind, inputs } => {
            if state.program.kind != ProgramKind::ContinuousContribution {
                return Err(VerificationError::new(
                    VerificationErrorKind::ContributionProgramKindMismatch,
                    "EmitContribution requires a ContinuousContribution program",
                ));
            }
            require_inputs(inputs, kind.inputs(), registers)?;
            Ok((work_price::EMISSION, Flow::Continues))
        }
        Operation::EmitRestriction { kind, inputs } => {
            verify_restriction(*kind, inputs, registers, state)
        }
        Operation::If {
            condition,
            then_operations,
            else_operations,
        } => verify_if(
            *condition,
            then_operations,
            else_operations,
            registers,
            state,
            depth,
        ),
        Operation::ForEach {
            collection,
            item,
            maximum,
            authority,
            operations,
        } => verify_for_each(
            *collection,
            *item,
            (*maximum, *authority),
            operations,
            registers,
            state,
            depth,
        ),
        Operation::Simultaneous {
            maximum,
            operations,
        } => verify_simultaneous(*maximum, operations, registers, state, depth),
        Operation::Return | Operation::Fail { .. } => {
            Ok((work_price::TERMINATOR, Flow::Terminated))
        }
    }
}

fn verify_query<Q: ProgramQuery<A>, A: ProgramAction>(
    out: Register,
    kind: Q,
    inputs: &[Register],
    registers: &mut BTreeMap<u16, ValueType>,
    capabilities: &mut BTreeSet<Capability<A>>,
) -> Result<(u64, Flow), VerificationError> {
    let contract = kind.contract();
    let (expected, result, capability) = (contract.inputs, contract.output, contract.capability);
    require_inputs(inputs, expected, registers)?;
    require_output(out, result, registers)?;
    if let Some(capability) = capability {
        capabilities.insert(capability);
    }
    let work = work_price::query(kind).ok_or_else(|| {
        VerificationError::new(VerificationErrorKind::WorkOverflow, "query work overflow")
    })?;
    Ok((work, Flow::Continues))
}

fn verify_duration_constant(
    out: Register,
    value: &super::DurationKind,
    registers: &mut BTreeMap<u16, ValueType>,
) -> Result<(u64, Flow), VerificationError> {
    if matches!(value, super::DurationKind::WhileConditions(conditions)
        if conditions.is_empty()
            || conditions.len() > super::MAXIMUM_DURATION_CONDITIONS
            || conditions.windows(2).any(|pair| pair[0] >= pair[1]))
    {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            "duration conditions must be nonempty, bounded, ordered, and unique",
        ));
    }
    verify_constant(out, ValueType::Duration, registers)
}
fn verify_capture<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    capture_tag: u16,
    value: Register,
    registers: &BTreeMap<u16, ValueType>,
    state: &VerifyState<'_, Q, A, C>,
) -> Result<(u64, Flow), VerificationError> {
    let capture = state
        .program
        .captures
        .iter()
        .find(|capture| capture.tag == capture_tag)
        .ok_or_else(|| {
            VerificationError::new(VerificationErrorKind::UnknownCapture, "capture is absent")
        })?;
    require_type(value, capture.value_type, registers)?;
    Ok((work_price::CAPTURE, Flow::Continues))
}
fn verify_proposal<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    out: Option<Register>,
    kind: ProposalKind,
    inputs: &[Register],
    registers: &mut BTreeMap<u16, ValueType>,
    state: &mut VerifyState<'_, Q, A, C>,
) -> Result<(u64, Flow), VerificationError> {
    if !proposal_allowed(state.program.kind, kind) {
        return Err(VerificationError::new(
            VerificationErrorKind::ProposalNotAllowed,
            format!("{kind:?} is not allowed in {:?}", state.program.kind),
        ));
    }
    if let (ProposalKind::ZoneMove, Some(out)) = (kind, out) {
        if !matches!(
            state.program.kind,
            ProgramKind::Resolution | ProgramKind::TriggerResolution
        ) {
            return Err(VerificationError::new(
                VerificationErrorKind::ProposalNotAllowed,
                "result-bearing moves require resolution",
            ));
        }
        require_inputs(
            inputs,
            &[
                ValueType::ObjectSet,
                ValueType::Region,
                ValueType::Player,
                ValueType::Bool,
                ValueType::Bool,
            ],
            registers,
        )?;
        if !crate::zone_move_arrivals_capture(out)
            .is_some_and(|capture| state.program.captures.contains(&capture))
        {
            return Err(VerificationError::new(
                VerificationErrorKind::UnknownCapture,
                "result-bearing zone move requires its arrival capture",
            ));
        }
        state.used_capabilities.insert(Capability::ZoneMoveProposal);
    } else {
        proposal_signature(kind, inputs, registers, &mut state.used_capabilities)?;
    }
    let Some(out) = out else {
        if kind == ProposalKind::DestroyObjects {
            return Err(VerificationError::new(
                VerificationErrorKind::ProposalNotAllowed,
                "destruction proposal requires a result",
            ));
        }
        return Ok((work_price::PROPOSAL, Flow::Continues));
    };
    let result = match kind {
        ProposalKind::Damage => ValueType::DamageResult,
        ProposalKind::ZoneMove | ProposalKind::DestroyObjects => ValueType::ObjectSet,
        ProposalKind::LifeChange
        | ProposalKind::Draw
        | ProposalKind::CounterChange
        | ProposalKind::CreateToken
        | ProposalKind::CreateTokenCopy
        | ProposalKind::Discard
        | ProposalKind::TapState
        | ProposalKind::Reveal
        | ProposalKind::RecordChosenValue => {
            return Err(VerificationError::new(
                VerificationErrorKind::ProposalNotAllowed,
                "this proposal kind does not expose a typed result",
            ));
        }
    };
    require_output(out, result, registers)?;
    Ok((work_price::proposal_with_result(kind), Flow::Continues))
}
fn verify_zone_move_then<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    inputs: &[Register],
    operations: &[Operation<Q, A, C>],
    registers: &BTreeMap<u16, ValueType>,
    state: &mut VerifyState<'_, Q, A, C>,
    depth: usize,
) -> Result<(u64, Flow), VerificationError> {
    if state.program.kind != ProgramKind::Resolution {
        return Err(VerificationError::new(
            VerificationErrorKind::ProposalNotAllowed,
            "deferred zone-move effects require a resolution program",
        ));
    }
    let mut block_scope = registers.clone();
    proposal_signature(
        ProposalKind::ZoneMove,
        inputs,
        &block_scope,
        &mut state.used_capabilities,
    )?;
    if !deferred_zone_move_operations_are_supported(operations)? {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSimultaneousOperation,
            "deferred zone-move blocks support only zone-move and draw proposals",
        ));
    }
    let (body_work, flow) = verify_operations(operations, &mut block_scope, state, depth + 1)?;
    if flow != Flow::Continues {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSimultaneousOperation,
            "deferred zone-move blocks cannot terminate their enclosing program",
        ));
    }
    let work = work_price::PROPOSAL
        .checked_add(body_work)
        .and_then(|work| work.checked_add(work_price::BRANCH))
        .ok_or_else(|| {
            VerificationError::new(
                VerificationErrorKind::WorkOverflow,
                "deferred zone-move work overflow",
            )
        })?;
    Ok((work, Flow::Continues))
}
fn deferred_zone_move_operations_are_supported<
    Q: ProgramQuery<A>,
    A: ProgramAction,
    C: ProgramContribution,
>(
    operations: &[Operation<Q, A, C>],
) -> Result<bool, VerificationError> {
    let mut contains_proposal = false;
    for operation in operations {
        match operation {
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove | ProposalKind::Draw,
                ..
            } => contains_proposal = true,
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                contains_proposal |= deferred_zone_move_operations_are_supported(then_operations)?;
                contains_proposal |= deferred_zone_move_operations_are_supported(else_operations)?;
            }
            Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
                contains_proposal |= deferred_zone_move_operations_are_supported(operations)?;
            }
            Operation::Choose { .. }
            | Operation::ConstInt { .. }
            | Operation::ConstBool { .. }
            | Operation::ConstDuration { .. }
            | Operation::ConstScheduleBoundary { .. }
            | Operation::ConstEntryValueDomain { .. }
            | Operation::ConstVoteDomain { .. }
            | Operation::ConstCapturedRule { .. }
            | Operation::ConstCombatMembership { .. }
            | Operation::AsObjectSet { .. }
            | Operation::ConstSubtype { .. }
            | Operation::LoadCapture { .. }
            | Operation::Query { .. }
            | Operation::ResolveRegion { .. }
            | Operation::Select { .. }
            | Operation::ValidateTarget { .. }
            | Operation::CheckedSubtractFloorZero { .. }
            | Operation::CheckedAdd { .. }
            | Operation::CheckedSubtract { .. }
            | Operation::CompareInt { .. }
            | Operation::CheckedDivide { .. }
            | Operation::CheckedNegate { .. }
            | Operation::CheckedMultiply { .. }
            | Operation::AsTarget { .. } => {}
            Operation::ProposeEvent { .. }
            | Operation::ProposeEventWithResult { .. }
            | Operation::ProposeZoneMoveThen { .. }
            | Operation::Capture { .. }
            | Operation::CalculateCost { .. }
            | Operation::PayCost { .. }
            | Operation::ReplaceDamage { .. }
            | Operation::NativeCall { .. }
            | Operation::ApplyAction { .. }
            | Operation::EmitContribution { .. }
            | Operation::EmitRestriction { .. }
            | Operation::Return
            | Operation::Fail { .. } => return Ok(false),
        }
    }
    Ok(contains_proposal)
}

fn verify_target_address(
    out: Register,
    input: Register,
    registers: &mut BTreeMap<u16, ValueType>,
) -> Result<(u64, Flow), VerificationError> {
    if !matches!(input.value_type, ValueType::Player | ValueType::Object) {
        return Err(VerificationError::new(
            VerificationErrorKind::RegisterTypeMismatch,
            format!(
                "r{} is {:?}, expected Player or Object",
                input.index, input.value_type
            ),
        ));
    }
    require_type(input, input.value_type, registers)?;
    require_output(out, ValueType::Target, registers)?;
    Ok((work_price::TARGET_ADDRESS, Flow::Continues))
}

fn verify_integer_operation<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    operation: &Operation<Q, A, C>,
    registers: &mut BTreeMap<u16, ValueType>,
) -> Result<(u64, Flow), VerificationError> {
    let (out, left, right, output_type) = match operation {
        Operation::CheckedSubtractFloorZero { out, left, right }
        | Operation::CheckedAdd { out, left, right }
        | Operation::CheckedSubtract { out, left, right }
        | Operation::CheckedMultiply { out, left, right } => (*out, *left, *right, ValueType::Int),
        Operation::CompareInt {
            out, left, right, ..
        } => (*out, *left, *right, ValueType::Bool),
        Operation::CheckedDivide {
            out,
            dividend,
            divisor,
            ..
        } => (*out, *dividend, *divisor, ValueType::Int),
        Operation::CheckedNegate { out, input } => (*out, *input, *input, ValueType::Int),
        _ => unreachable!("integer verifier received a non-integer operation"),
    };
    require_type(left, ValueType::Int, registers)?;
    require_type(right, ValueType::Int, registers)?;
    require_output(out, output_type, registers)?;
    Ok((work_price::INTEGER, Flow::Continues))
}

fn verify_load_capture<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    out: Register,
    capture_tag: u16,
    registers: &mut BTreeMap<u16, ValueType>,
    state: &VerifyState<'_, Q, A, C>,
) -> Result<(u64, Flow), VerificationError> {
    let capture = state
        .program
        .captures
        .iter()
        .find(|capture| capture.tag == capture_tag)
        .ok_or_else(|| {
            VerificationError::new(VerificationErrorKind::UnknownCapture, "capture is absent")
        })?;
    require_output(out, capture.value_type, registers)?;
    Ok((work_price::CONSTANT, Flow::Continues))
}

fn verify_action<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    kind: A,
    inputs: &[Register],
    continuation_slot: Option<u16>,
    item_bound: u16,
    registers: &BTreeMap<u16, ValueType>,
    state: &mut VerifyState<'_, Q, A, C>,
) -> Result<(u64, Flow), VerificationError> {
    check_bound(item_bound)?;
    let contract = kind.contract();
    if !contract.allowed_program_kinds.contains(&state.program.kind) {
        return Err(VerificationError::new(
            VerificationErrorKind::ActionProgramKindMismatch,
            format!("{kind:?} is unavailable to {:?}", state.program.kind),
        ));
    }
    require_contract_inputs(inputs, kind, &contract, state.program.kind, registers)?;
    match (kind.invocation_suspension(inputs.len()), continuation_slot) {
        (ActionSuspension::Never, None) => {}
        (
            ActionSuspension::TypedContinuation
            | ActionSuspension::TypedContinuationWithCaptures(_),
            Some(slot),
        ) => {
            if !state.continuations.insert(slot) {
                return Err(VerificationError::new(
                    VerificationErrorKind::DuplicateContinuation,
                    format!("continuation slot {slot} is duplicated"),
                ));
            }
        }
        _ => {
            return Err(VerificationError::new(
                VerificationErrorKind::ActionContinuationMismatch,
                format!("{kind:?} has an invalid continuation slot"),
            ));
        }
    }
    let capabilities = kind
        .invocation_capabilities(inputs.len(), state.program)
        .ok_or_else(|| {
            VerificationError::new(
                VerificationErrorKind::InvalidSemanticValue,
                format!("{kind:?} is invalid in this program shape"),
            )
        })?;
    state.used_capabilities.insert(Capability::CoreAction(kind));
    state.used_capabilities.extend(capabilities.iter().copied());
    let work = work_price::action(kind, item_bound).ok_or_else(|| {
        VerificationError::new(VerificationErrorKind::WorkOverflow, "action work overflow")
    })?;
    Ok((work, Flow::Continues))
}

fn verify_native_call<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    operation_id: u32,
    inputs: &[Register],
    output: Option<Register>,
    item_bound: u16,
    registers: &mut BTreeMap<u16, ValueType>,
    state: &mut VerifyState<'_, Q, A, C>,
) -> Result<(u64, Flow), VerificationError> {
    check_bound(item_bound)?;
    let signature = state
        .native_registry
        .operations
        .get(&operation_id)
        .ok_or_else(|| {
            VerificationError::new(
                VerificationErrorKind::UnknownNativeOperation,
                format!("native operation {operation_id} is absent"),
            )
        })?;
    if !signature
        .allowed_program_kinds
        .contains(&state.program.kind)
    {
        return Err(VerificationError::new(
            VerificationErrorKind::NativeProgramKindMismatch,
            format!(
                "native operation {operation_id} is unavailable to {:?}",
                state.program.kind
            ),
        ));
    }
    if signature.codec_version != program_codec_version(state.program) {
        return Err(VerificationError::new(
            VerificationErrorKind::NativeCodecMismatch,
            format!(
                "native operation {operation_id} uses codec {}, expected {}",
                signature.codec_version,
                program_codec_version(state.program)
            ),
        ));
    }
    if signature.provenance.is_empty() || signature.semantic_version == 0 {
        return Err(VerificationError::new(
            VerificationErrorKind::IncompleteNativeContract,
            format!("native operation {operation_id} lacks versioned provenance"),
        ));
    }
    require_inputs(inputs, &signature.inputs, registers)?;
    match (output, signature.output) {
        (Some(output), Some(value_type)) => require_output(output, value_type, registers)?,
        (None, None) => {}
        _ => {
            return Err(VerificationError::new(
                VerificationErrorKind::NativeOutputMismatch,
                "native output does not match its signature",
            ));
        }
    }
    state.used_capabilities.insert(signature.capability);
    state
        .used_capabilities
        .extend(signature.required_capabilities.iter().copied());
    let work = work_price::native(signature, item_bound).ok_or_else(|| {
        VerificationError::new(VerificationErrorKind::WorkOverflow, "native work overflow")
    })?;
    Ok((work, Flow::Continues))
}

fn verify_if<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    condition: Register,
    then_operations: &[Operation<Q, A, C>],
    else_operations: &[Operation<Q, A, C>],
    registers: &BTreeMap<u16, ValueType>,
    state: &mut VerifyState<'_, Q, A, C>,
    depth: usize,
) -> Result<(u64, Flow), VerificationError> {
    require_type(condition, ValueType::Bool, registers)?;
    let mut then_scope = registers.clone();
    let (then_work, then_flow) =
        verify_operations(then_operations, &mut then_scope, state, depth + 1)?;
    let mut else_scope = registers.clone();
    let (else_work, else_flow) =
        verify_operations(else_operations, &mut else_scope, state, depth + 1)?;
    let flow = if then_flow == Flow::Terminated && else_flow == Flow::Terminated {
        Flow::Terminated
    } else {
        Flow::Continues
    };
    let work = work_price::BRANCH
        .checked_add(then_work.max(else_work))
        .ok_or_else(|| {
            VerificationError::new(VerificationErrorKind::WorkOverflow, "branch work overflow")
        })?;
    Ok((work, flow))
}

fn verify_for_each<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    collection: Register,
    item: Register,
    bounds: (u16, IterationAuthority),
    operations: &[Operation<Q, A, C>],
    registers: &BTreeMap<u16, ValueType>,
    state: &mut VerifyState<'_, Q, A, C>,
    depth: usize,
) -> Result<(u64, Flow), VerificationError> {
    let (maximum, authority) = bounds;
    check_bound(maximum)?;
    if authority != IterationAuthority::FiniteCollection {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidIterationAuthority,
            "finite collection loops require FiniteCollection authority",
        ));
    }
    let item_type = match collection.value_type {
        ValueType::ObjectSet => ValueType::Object,
        ValueType::PlayerSet => ValueType::Player,
        ValueType::TargetSet => ValueType::Target,
        _ => {
            return Err(VerificationError::new(
                VerificationErrorKind::RegisterTypeMismatch,
                "finite iteration requires an object, player, or target set",
            ));
        }
    };
    require_type(collection, collection.value_type, registers)?;
    if item.value_type != item_type {
        return Err(VerificationError::new(
            VerificationErrorKind::IterationItemType,
            "iteration item type must match its finite collection",
        ));
    }
    let mut body_scope = registers.clone();
    define(&mut body_scope, item)?;
    let (body_work, _) = verify_operations(operations, &mut body_scope, state, depth + 1)?;
    let work = u64::from(maximum)
        .checked_mul(body_work)
        .and_then(|work| work.checked_add(work_price::ITERATION))
        .ok_or_else(|| {
            VerificationError::new(VerificationErrorKind::WorkOverflow, "loop work overflow")
        })?;
    Ok((work, Flow::Continues))
}

fn verify_simultaneous<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    maximum: u16,
    operations: &[Operation<Q, A, C>],
    registers: &BTreeMap<u16, ValueType>,
    state: &mut VerifyState<'_, Q, A, C>,
    depth: usize,
) -> Result<(u64, Flow), VerificationError> {
    if maximum == 0 {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSimultaneousOperation,
            "a simultaneous batch requires a nonzero aggregate bound",
        ));
    }
    if !matches!(
        state.program.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSimultaneousOperation,
            "simultaneous event batches require a resolution program",
        ));
    }
    let mut kind = None;
    simultaneous_operations_are_homogeneous(operations, &mut kind)?;
    if kind.is_none() {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSimultaneousOperation,
            "a simultaneous block must contain at least one zone-move, damage or counter-change proposal",
        ));
    }
    let mut block_scope = registers.clone();
    let (body_work, flow) = verify_operations(operations, &mut block_scope, state, depth + 1)?;
    if flow != Flow::Continues {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSimultaneousOperation,
            "simultaneous blocks cannot terminate their enclosing program",
        ));
    }
    let work = body_work
        .checked_add(u64::from(maximum))
        .and_then(|work| work.checked_add(work_price::SIMULTANEOUS_BASE))
        .ok_or_else(|| {
            VerificationError::new(
                VerificationErrorKind::WorkOverflow,
                "simultaneous batch work overflow",
            )
        })?;
    Ok((work, Flow::Continues))
}

fn simultaneous_operations_are_homogeneous<
    Q: ProgramQuery<A>,
    A: ProgramAction,
    C: ProgramContribution,
>(
    operations: &[Operation<Q, A, C>],
    expected: &mut Option<ProposalKind>,
) -> Result<(), VerificationError> {
    for operation in operations {
        match operation {
            Operation::ProposeEvent {
                kind:
                    kind @ (ProposalKind::ZoneMove | ProposalKind::Damage | ProposalKind::CounterChange),
                ..
            } => {
                if expected.is_some_and(|previous| previous != *kind) {
                    return Err(VerificationError::new(
                        VerificationErrorKind::InvalidSimultaneousOperation,
                        "a simultaneous block cannot mix proposal kinds",
                    ));
                }
                *expected = Some(*kind);
            }
            Operation::ProposeEvent { .. }
            | Operation::ProposeEventWithResult { .. }
            | Operation::ProposeZoneMoveThen { .. }
            | Operation::Capture { .. }
            | Operation::CalculateCost { .. }
            | Operation::PayCost { .. }
            | Operation::ReplaceDamage { .. }
            | Operation::NativeCall { .. }
            | Operation::ApplyAction { .. }
            | Operation::EmitContribution { .. }
            | Operation::EmitRestriction { .. }
            | Operation::Simultaneous { .. }
            | Operation::Return
            | Operation::Fail { .. } => {
                return Err(VerificationError::new(
                    VerificationErrorKind::InvalidSimultaneousOperation,
                    "simultaneous blocks support only data operations, choices and homogeneous zone-move, damage or counter-change proposals",
                ));
            }
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                simultaneous_operations_are_homogeneous(then_operations, expected)?;
                simultaneous_operations_are_homogeneous(else_operations, expected)?;
            }
            Operation::ForEach { operations, .. } => {
                simultaneous_operations_are_homogeneous(operations, expected)?;
            }
            Operation::Choose { .. }
            | Operation::ConstInt { .. }
            | Operation::ConstBool { .. }
            | Operation::ConstDuration { .. }
            | Operation::ConstScheduleBoundary { .. }
            | Operation::ConstEntryValueDomain { .. }
            | Operation::ConstVoteDomain { .. }
            | Operation::ConstCapturedRule { .. }
            | Operation::ConstCombatMembership { .. }
            | Operation::AsObjectSet { .. }
            | Operation::ConstSubtype { .. }
            | Operation::LoadCapture { .. }
            | Operation::Query { .. }
            | Operation::ResolveRegion { .. }
            | Operation::Select { .. }
            | Operation::ValidateTarget { .. }
            | Operation::CheckedSubtractFloorZero { .. }
            | Operation::CheckedAdd { .. }
            | Operation::CheckedSubtract { .. }
            | Operation::CompareInt { .. }
            | Operation::CheckedDivide { .. }
            | Operation::CheckedNegate { .. }
            | Operation::CheckedMultiply { .. }
            | Operation::AsTarget { .. } => {}
        }
    }
    Ok(())
}

#[path = "verify_selector.rs"]
mod selector;

const fn decision_result_type(kind: DecisionKind) -> ValueType {
    match kind {
        DecisionKind::ChooseOne => ValueType::Target,
        DecisionKind::ChooseMany => ValueType::TargetSet,
        DecisionKind::Order => ValueType::ObjectSet,
        DecisionKind::Divide | DecisionKind::LandType => ValueType::Int,
        DecisionKind::NameValue => ValueType::Definition,
        DecisionKind::NameCard => ValueType::CardName,
        DecisionKind::Color => ValueType::Color,
        DecisionKind::Boolean => ValueType::Bool,
        DecisionKind::BasicLandType => ValueType::BasicLandType,
        DecisionKind::CounterKind => ValueType::CounterKind,
        DecisionKind::CreatureType => ValueType::Subtype,
    }
}

const fn capture_allowed(kind: ProgramKind, capture: CaptureKind) -> bool {
    match kind {
        ProgramKind::TriggerCondition => matches!(
            capture,
            CaptureKind::SourceAtCreation
                | CaptureKind::ControllerAtCreation
                | CaptureKind::LastKnownReference
                | CaptureKind::LinkedAbility
        ),
        ProgramKind::ProjectionContribution => !matches!(
            capture,
            CaptureKind::LockedTarget | CaptureKind::ChosenValue
        ),
        _ => true,
    }
}

const fn proposal_allowed(kind: ProgramKind, proposal: ProposalKind) -> bool {
    match kind {
        ProgramKind::Resolution | ProgramKind::TriggerResolution => true,
        ProgramKind::StateBasedAction => !matches!(proposal, ProposalKind::DestroyObjects),
        ProgramKind::ActivatedCost => matches!(proposal, ProposalKind::CounterChange),
        ProgramKind::Replacement => matches!(proposal, ProposalKind::LifeChange),
        ProgramKind::TriggerCondition
        | ProgramKind::ContinuousContribution
        | ProgramKind::ProjectionContribution => false,
    }
}

const fn program_codec_version<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    program: &Program<Q, A, C>,
) -> u16 {
    program.continuation_version
}

fn verify_restriction<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    kind: RestrictionKind,
    inputs: &[Register],
    registers: &BTreeMap<u16, ValueType>,
    state: &mut VerifyState<'_, Q, A, C>,
) -> Result<(u64, Flow), VerificationError> {
    if state.program.kind != ProgramKind::ContinuousContribution {
        return Err(VerificationError::new(
            VerificationErrorKind::RestrictionProgramKindMismatch,
            "EmitRestriction requires a ContinuousContribution program",
        ));
    }
    if kind == RestrictionKind::OptionalSkipDrawDuringDrawStep && inputs.len() == 1 {
        require_inputs(inputs, &[ValueType::Bool], registers)?;
    } else {
        require_inputs(inputs, kind.inputs(), registers)?;
    }
    if let Some(capability) = kind.required_capability_for() {
        state.used_capabilities.insert(capability);
    }
    Ok((work_price::EMISSION, Flow::Continues))
}

fn verify_region(
    out: Register,
    kind: RegionKind,
    owner: Option<Register>,
    registers: &mut BTreeMap<u16, ValueType>,
) -> Result<(), VerificationError> {
    let player_scoped = matches!(
        kind,
        RegionKind::Library | RegionKind::Hand | RegionKind::Graveyard
    );
    if player_scoped != owner.is_some() {
        return Err(VerificationError::new(
            VerificationErrorKind::RegionOwnerMismatch,
            format!("{kind:?} has an invalid owner shape"),
        ));
    }
    if let Some(owner) = owner {
        require_type(owner, ValueType::Player, registers)?;
    }
    require_output(out, ValueType::Region, registers)
}

fn verify_target(
    target: Register,
    registers: &BTreeMap<u16, ValueType>,
) -> Result<(), VerificationError> {
    let Some(actual) = registers.get(&target.index).copied() else {
        return Err(VerificationError::new(
            VerificationErrorKind::UninitializedRegister,
            format!("r{} is not initialized", target.index),
        ));
    };
    if actual != target.value_type || !matches!(actual, ValueType::Target | ValueType::Player) {
        return Err(VerificationError::new(
            VerificationErrorKind::RegisterTypeMismatch,
            format!(
                "r{} is {actual:?}; target validation requires Target or Player",
                target.index
            ),
        ));
    }
    Ok(())
}

fn proposal_signature<A: ProgramAction>(
    kind: ProposalKind,
    inputs: &[Register],
    registers: &BTreeMap<u16, ValueType>,
    capabilities: &mut BTreeSet<Capability<A>>,
) -> Result<(), VerificationError> {
    if kind == ProposalKind::Damage {
        use ValueType::{Ability, Int, Object, Player, Target};
        // Divided damage names the ability and target group whose announced
        // per-target assignments supply each recipient's share.
        if require_inputs(inputs, &[Target, Ability, Int, Int], registers).is_err()
            && require_inputs(inputs, &[Target, Int], registers).is_err()
            && require_inputs(inputs, &[Player, Int], registers).is_err()
        {
            require_inputs(inputs, &[Object, Int], registers)?;
        }
        capabilities.insert(Capability::DamageProposal);
        return Ok(());
    }
    if kind == ProposalKind::RecordChosenValue {
        if require_inputs(inputs, &[ValueType::Target, ValueType::Color], registers).is_err()
            && require_inputs(inputs, &[ValueType::Target, ValueType::CardName], registers).is_err()
        {
            require_inputs(
                inputs,
                &[ValueType::Target, ValueType::BasicLandType],
                registers,
            )?;
        }
        capabilities.insert(Capability::ChoiceRecordProposal);
        return Ok(());
    }
    if kind == ProposalKind::CreateToken && inputs.len() == 5 {
        require_inputs(
            inputs,
            &[
                ValueType::Definition,
                ValueType::Player,
                ValueType::Int,
                ValueType::Bool,
                ValueType::Bool,
            ],
            registers,
        )?;
        capabilities.insert(Capability::CreateTokenProposal);
        return Ok(());
    }
    if kind == ProposalKind::CreateToken && inputs.len() == 4 {
        require_inputs(
            inputs,
            &[
                ValueType::Definition,
                ValueType::Player,
                ValueType::Int,
                ValueType::Bool,
            ],
            registers,
        )?;
        capabilities.insert(Capability::CreateTokenProposal);
        return Ok(());
    }
    let (types, capability): (&[ValueType], Capability<A>) = match kind {
        ProposalKind::RecordChosenValue => unreachable!("validated typed chosen value"),
        ProposalKind::Reveal => (
            &[ValueType::ObjectSet, ValueType::PlayerSet],
            Capability::RevealProposal,
        ),
        ProposalKind::Damage => unreachable!("damage has two valid recipient signatures"),
        ProposalKind::LifeChange => (
            &[ValueType::Player, ValueType::Int],
            Capability::LifeChangeProposal,
        ),
        ProposalKind::ZoneMove if inputs.len() == 4 => (
            &[
                ValueType::Target,
                ValueType::Region,
                ValueType::Player,
                ValueType::Bool,
            ],
            Capability::ZoneMoveProposal,
        ),
        ProposalKind::ZoneMove => (
            &[ValueType::Target, ValueType::Region, ValueType::Player],
            Capability::ZoneMoveProposal,
        ),
        ProposalKind::Draw => (
            &[ValueType::Player, ValueType::Int],
            Capability::DrawProposal,
        ),
        ProposalKind::CounterChange => (
            &[ValueType::Target, ValueType::Int, ValueType::Int],
            Capability::CounterChangeProposal,
        ),
        ProposalKind::CreateToken => (
            &[ValueType::Definition, ValueType::Player, ValueType::Int],
            Capability::CreateTokenProposal,
        ),
        ProposalKind::CreateTokenCopy if inputs.len() == 4 => (
            &[
                ValueType::Object,
                ValueType::Definition,
                ValueType::Player,
                ValueType::Int,
            ],
            Capability::CreateTokenProposal,
        ),
        ProposalKind::CreateTokenCopy => (
            &[ValueType::Target, ValueType::Definition, ValueType::Player],
            Capability::CreateTokenProposal,
        ),
        ProposalKind::Discard => (&[ValueType::Object], Capability::DiscardProposal),
        ProposalKind::DestroyObjects => (
            &[ValueType::ObjectSet, ValueType::Bool],
            Capability::ZoneMoveProposal,
        ),
        ProposalKind::TapState => (
            &[ValueType::Target, ValueType::Bool],
            Capability::TapStateProposal,
        ),
    };
    require_inputs(inputs, types, registers)?;
    capabilities.insert(capability);
    Ok(())
}

fn check_bound(bound: u16) -> Result<(), VerificationError> {
    if bound == 0 || bound > MAXIMUM_BOUNDED_ITEMS {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidCollectionBound,
            format!("bound {bound} is outside 1..={MAXIMUM_BOUNDED_ITEMS}"),
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "verify_prevention_tests.rs"]
mod prevention_tests;

#[cfg(test)]
#[path = "verify_proposal_tests.rs"]
mod proposal_tests;

#[cfg(test)]
#[path = "verify_activation_count_tests.rs"]
mod activation_count_tests;
#[cfg(test)]
#[path = "verify_attached_object_move_tests.rs"]
mod attached_object_move_tests;
#[cfg(test)]
#[path = "verify_chosen_color_tests.rs"]
mod chosen_color_tests;
#[cfg(test)]
#[path = "verify_combat_assignment_tests.rs"]
mod combat_assignment_tests;
#[cfg(test)]
#[path = "verify_contribution_tests.rs"]
mod contribution_tests;
#[cfg(test)]
#[path = "verify_copy_decision_tests.rs"]
mod copy_decision_tests;
#[cfg(test)]
#[path = "verify_counter_payment_tests.rs"]
mod counter_payment_tests;
#[cfg(test)]
#[path = "verify_coven_tests.rs"]
mod coven_tests;
#[cfg(test)]
#[path = "verify_damage_death_replacement_tests.rs"]
mod damage_death_replacement_tests;
#[cfg(test)]
#[path = "verify_damage_result_tests.rs"]
mod damage_result_tests;
#[cfg(test)]
#[path = "verify_destruction_count_damage_tests.rs"]
mod destruction_count_damage_tests;
#[cfg(test)]
#[path = "verify_discard_action_tests.rs"]
mod discard_action_tests;
#[cfg(test)]
#[path = "verify_draw_life_tests.rs"]
mod draw_life_tests;
#[cfg(test)]
#[path = "verify_entry_decision_tests.rs"]
mod entry_decision_tests;
#[cfg(test)]
#[path = "verify_equalization_tests.rs"]
mod equalization_tests;
#[cfg(test)]
#[path = "verify_ferocious_tests.rs"]
mod ferocious_tests;
#[cfg(test)]
#[path = "verify_forced_mana_transfer_tests.rs"]
mod forced_mana_transfer_tests;
#[cfg(test)]
#[path = "verify_ice_action_tests.rs"]
mod ice_action_tests;
#[cfg(test)]
#[path = "verify_infusion_tests.rs"]
mod infusion_tests;
#[cfg(test)]
#[path = "verify_life_paid_mana_tests.rs"]
mod life_paid_mana_tests;
#[cfg(test)]
#[path = "verify_marked_land_tests.rs"]
mod marked_land_tests;
#[cfg(test)]
#[path = "verify_optional_destruction_tests.rs"]
mod optional_destruction_tests;
#[cfg(test)]
#[path = "verify_ordered_region_tests.rs"]
mod ordered_region_tests;
#[cfg(test)]
#[path = "verify_ordered_resolution_action_tests.rs"]
mod ordered_resolution_action_tests;
#[cfg(test)]
#[path = "verify_owner_action_tests.rs"]
mod owner_action_tests;
#[cfg(test)]
#[path = "verify_public_decision_tests.rs"]
mod public_decision_tests;
#[cfg(test)]
#[path = "verify_raid_tests.rs"]
mod raid_tests;
#[cfg(test)]
#[path = "verify_random_outcome_tests.rs"]
mod random_outcome_tests;
#[cfg(test)]
#[path = "verify_revolt_tests.rs"]
mod revolt_tests;
#[cfg(test)]
#[path = "verify_sacrifice_objects_tests.rs"]
mod sacrifice_objects_tests;
#[cfg(test)]
#[path = "verify_schedule_boundary_tests.rs"]
mod schedule_boundary_tests;
#[cfg(test)]
#[path = "verify_source_counter_life_tests.rs"]
mod source_counter_life_tests;
#[cfg(test)]
#[path = "verify_target_player_mana_tests.rs"]
mod target_player_mana_tests;
#[cfg(test)]
#[path = "verify_target_set_tests.rs"]
mod target_set_tests;
#[cfg(test)]
#[path = "verify_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "verify_trigger_condition_tests.rs"]
mod trigger_condition_tests;
#[cfg(test)]
#[path = "verify_turn_history_tests.rs"]
mod turn_history_tests;
