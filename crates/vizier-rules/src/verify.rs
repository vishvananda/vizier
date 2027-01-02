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
    let (used, report) = walk(program, native_registry)?;
    if used != program.required_capabilities {
        return Err(VerificationError::new(
            VerificationErrorKind::CapabilityMismatch,
            format!(
                "declared {:?}, used {:?}",
                program.required_capabilities, used
            ),
        ));
    }
    Ok(report)
}

/// The capabilities that the operations of a program use. A compiler that
/// composes a program from several owners declares exactly these.
///
/// # Errors
///
/// Returns the first verification error of the program's operations.
pub fn used_capabilities<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    program: &Program<Q, A, C>,
    native_registry: &NativeRegistryIr<A>,
) -> Result<BTreeSet<Capability<A>>, VerificationError> {
    walk(program, native_registry).map(|(used, _)| used)
}

/// Every check but the comparison of the declared capabilities.
fn walk<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    program: &Program<Q, A, C>,
    native_registry: &NativeRegistryIr<A>,
) -> Result<(BTreeSet<Capability<A>>, VerificationReport), VerificationError> {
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
        if capture.tag == crate::GATHERED_COLORS_CAPTURE
            && (capture.value_type != ValueType::Color
                || capture.kind != CaptureKind::ChosenValue
                || !crate::choice_prefix::gathers_colors(program)
                || !matches!(
                    program.kind,
                    ProgramKind::Resolution | ProgramKind::TriggerResolution
                ))
        {
            return Err(VerificationError::new(
                VerificationErrorKind::CaptureTimeMismatch,
                "gathered colors need a resolution choice of color",
            ));
        }
        if capture.tag == crate::PROLIFERATE_TOTAL_CAPTURE
            && (capture.value_type != ValueType::Int
                || capture.kind != CaptureKind::ChosenValue
                || !matches!(
                    program.kind,
                    ProgramKind::Resolution | ProgramKind::TriggerResolution
                ))
        {
            return Err(VerificationError::new(
                VerificationErrorKind::CaptureTimeMismatch,
                "a repetition count must be a resolution integer",
            ));
        }
        if capture.tag == crate::GATHERED_CREATURE_TYPES_CAPTURE
            && (capture.value_type != ValueType::Subtype
                || capture.kind != CaptureKind::ChosenValue
                || !crate::choice_prefix::gathers_creature_types(program)
                || !matches!(
                    program.kind,
                    ProgramKind::Resolution | ProgramKind::TriggerResolution
                ))
        {
            return Err(VerificationError::new(
                VerificationErrorKind::CaptureTimeMismatch,
                "gathered creature types need a resolution choice of subtype",
            ));
        }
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
        in_iteration: false,
        loop_outer: None,
        repeats: false,
        maximum_registers: registers.len(),
        int_constants: BTreeMap::new(),
    };
    let (work, flow) = verify_operations(&program.operations, &mut registers, &mut state, 0)?;
    if flow != Flow::Terminated {
        return Err(VerificationError::new(
            VerificationErrorKind::MissingTerminator,
            "every program path must end in Return or Fail",
        ));
    }
    // Each repetition of a process charges its operations again.
    let passes = if state.repeats {
        u64::from(crate::MAXIMUM_BOUNDED_ITEMS)
    } else {
        1
    };
    let report = VerificationReport {
        worst_case_work: work.checked_mul(passes).ok_or_else(|| {
            VerificationError::new(
                VerificationErrorKind::WorkOverflow,
                "repeated program work overflow",
            )
        })?,
        register_count: state.maximum_registers,
        continuation_count: state.continuations.len(),
    };
    Ok((state.used_capabilities, report))
}

struct VerifyState<'a, Q, A, C> {
    program: &'a Program<Q, A, C>,
    native_registry: &'a NativeRegistryIr<A>,
    used_capabilities: BTreeSet<Capability<A>>,
    continuations: BTreeSet<u16>,
    in_iteration: bool,
    /// The registers that stood before the innermost loop.
    loop_outer: Option<BTreeSet<u16>>,
    /// Whether an action goes back to the start of the program.
    repeats: bool,
    maximum_registers: usize,
    /// The value of each integer constant that is defined so far.
    int_constants: BTreeMap<u16, i64>,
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

fn verify_select<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    out: Register,
    inputs: &[Register],
    maximum: u16,
    selector: crate::SelectorKind,
    registers: &mut BTreeMap<u16, ValueType>,
    state: &mut VerifyState<'_, Q, A, C>,
) -> Result<(u64, Flow), VerificationError> {
    check_bound(maximum)?;
    let result = self::selector::verify_inputs(selector, inputs, registers)?;
    // An ordinary scalar of the same type does not identify each
    // player's answer. Bind the operand to the verified loop capture.
    if matches!(
        selector,
        crate::SelectorKind::ObjectsWithOwnersChosenType
            | crate::SelectorKind::ObjectsWithControllersChosenColor
    ) {
        let tag = if selector == crate::SelectorKind::ObjectsWithOwnersChosenType {
            crate::GATHERED_CREATURE_TYPES_CAPTURE
        } else {
            crate::GATHERED_COLORS_CAPTURE
        };
        if !state.program.operations.iter().any(|op| {
            matches!(op,
                    Operation::LoadCapture { out, capture_tag }
                        if *capture_tag == tag && inputs.get(1) == Some(out))
        }) {
            return Err(VerificationError::new(
                VerificationErrorKind::CaptureTimeMismatch,
                "the selector requires the gathered answers in turn order",
            ));
        }
    }
    require_output(out, result, registers)?;
    state
        .used_capabilities
        .insert(Capability::CandidateSelection);
    if matches!(
        selector,
        crate::SelectorKind::ObjectsInGraveyardsOfPlayers
            | crate::SelectorKind::ObjectsInHandsOfPlayers
    ) {
        state.used_capabilities.insert(Capability::RegionQuery);
    }
    Ok((
        work_price::selection(selector, inputs.len(), maximum)
            .expect("bounded selection work cannot overflow"),
        Flow::Continues,
    ))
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
        | Operation::ConstSubtype { .. }) => {
            if let Operation::ConstInt { out, value } = operation {
                state.int_constants.insert(out.index, *value);
            }
            constant::verify(operation, registers)
        }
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
        } => verify_select(*out, inputs, *maximum, *selector, registers, state),
        Operation::SelectMatching {
            out,
            objects,
            predicate,
            inputs,
            maximum,
        }
        | Operation::SelectEntering {
            out,
            objects,
            predicate,
            inputs,
            maximum,
            owners_control: _,
        } => {
            check_bound(*maximum)?;
            require_type(*objects, ValueType::ObjectSet, registers)?;
            self::predicate::verify(predicate, inputs, registers)?;
            require_output(*out, ValueType::ObjectSet, registers)?;
            state
                .used_capabilities
                .insert(Capability::CandidateSelection);
            Ok((
                work_price::matching(predicate, *maximum)
                    .expect("bounded predicate work cannot overflow"),
                Flow::Continues,
            ))
        }
        Operation::CountMoves {
            out,
            moves,
            predicate,
            inputs,
        } => {
            verify_count_moves(*moves, predicate.as_ref(), inputs, registers)?;
            require_output(*out, ValueType::Int, registers)?;
            state.used_capabilities.insert(Capability::StateQuery);
            Ok((
                work_price::count_moves(predicate.as_ref())
                    .expect("bounded predicate work cannot overflow"),
                Flow::Continues,
            ))
        }
        Operation::AggregateObjects {
            out,
            objects,
            measure,
            reduction,
            maximum,
        } => verify_aggregate(
            (*out, *objects),
            (measure, *reduction, *maximum),
            registers,
            state,
        ),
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
            verify_pay_cost(*out, cost, *payer, registers, state)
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
        Operation::ChooseOutsideCard {
            player,
            predicate,
            inputs,
            also,
            top_of_library: _,
            reveal: _,
            continuation_slot,
        } => {
            require_type(*player, ValueType::Player, registers)?;
            // An empty conjunction is a card of any quality. It reads nothing.
            let any_card = inputs.is_empty()
                && matches!(predicate, crate::ObjectPredicate::All(members) if members.is_empty());
            if !any_card {
                self::predicate::verify(predicate, inputs, registers)?;
            }
            if let Some(also) = also {
                require_type(*also, ValueType::ObjectSet, registers)?;
            }
            if !state.continuations.insert(*continuation_slot) {
                return Err(VerificationError::new(
                    VerificationErrorKind::DuplicateContinuation,
                    "continuation slot is duplicated",
                ));
            }
            state.used_capabilities.insert(Capability::PlayerDecision);
            Ok((
                work_price::matching(predicate, crate::MAXIMUM_BOUNDED_ITEMS)
                    .expect("bounded predicate work cannot overflow"),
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
        Operation::IntegerFunction {
            out,
            function,
            inputs,
        } => verify_integer_function(*out, *function, inputs, registers),
        Operation::AsTarget { out, input } => verify_target_address(*out, *input, registers),
        Operation::ProposeEvent { kind, inputs } => {
            verify_proposal(None, *kind, inputs, registers, state)
        }
        Operation::ProposeEventWithResult { out, kind, inputs } => {
            // A batch refuses every receipt, so the step is its own.
            if *kind == ProposalKind::CounterChange
                && !matches!(
                    state.program.kind,
                    ProgramKind::Resolution | ProgramKind::TriggerResolution
                )
            {
                return Err(VerificationError::new(
                    VerificationErrorKind::ProposalNotAllowed,
                    "a counter receipt needs its own resolution step",
                ));
            }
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
        Operation::ApplyAction { kind, .. } if depth != 0 && kind.requires_top_level() => {
            Err(VerificationError::new(
                VerificationErrorKind::ProposalNotAllowed,
                "this action needs its own top-level step",
            ))
        }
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
        Operation::EmitSpellCostAdjustment {
            predicate,
            inputs,
            amount,
            increase,
            ..
        } => {
            // An increase of no mana is an additional cost of another kind,
            // which the marker after it states.
            let changes = *amount > 0 || *increase;
            verify_spell_cost_adjustment(predicate.as_ref(), inputs, changes, registers, state)
        }
        Operation::ChangeSpell {
            inputs,
            next,
            changes,
        } => {
            spell_change::verify(
                state.program.kind,
                &state.program.parameters,
                inputs,
                next.as_ref(),
                changes,
                registers,
            )?;
            Ok((work_price::EMISSION, Flow::Continues))
        }
        Operation::EmitPlayPermission {
            permission,
            predicate,
            inputs,
        } => verify_play_permission(*permission, predicate.as_ref(), inputs, registers, state),
        Operation::EmitProtection { quality, inputs } => {
            verify_protection(quality, inputs, registers, state)
        }
        Operation::EmitDamageRule { rule } => verify_damage_rule(rule, registers, state),
        Operation::EmitGraveyardExile {
            predicate, inputs, ..
        } => verify_graveyard_exile(predicate.as_ref(), inputs, registers, state),
        Operation::EmitProhibition {
            act,
            predicate,
            inputs,
        } => verify_prohibition(*act, predicate.as_ref(), inputs, registers, state),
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

/// One number over a set of objects. A visit of a loop can aggregate only a
/// set that it made itself.
fn verify_aggregate<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    (out, objects): (Register, Register),
    (measure, reduction, maximum): (&crate::ObjectMeasure, crate::ObjectReduction, u16),
    registers: &mut BTreeMap<u16, ValueType>,
    state: &mut VerifyState<'_, Q, A, C>,
) -> Result<(u64, Flow), VerificationError> {
    check_bound(maximum)?;
    // A visit of a loop can aggregate a set that it made itself, such
    // as that player's own permanents or the card that the visit
    // exiled. The loop's bound multiplies the price of each visit.
    let own = state
        .loop_outer
        .as_ref()
        .is_some_and(|before| !before.contains(&objects.index));
    if state.in_iteration && !own {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidIterationAuthority,
            "an independent object aggregate must precede the loop",
        ));
    }
    if let crate::ObjectMeasure::Number(number) = measure
        && number.requires_literal_comparison()
    {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            "this live number requires a literal comparison",
        ));
    }
    let grouped = reduction == crate::ObjectReduction::LargestGroup;
    if matches!(measure, crate::ObjectMeasure::Quality(_))
        != (grouped || reduction == crate::ObjectReduction::CountDistinct)
        && (grouped || matches!(measure, crate::ObjectMeasure::Quality(_)))
    {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            "the values of a quality are counted, and only they are grouped",
        ));
    }
    if matches!(measure, crate::ObjectMeasure::Counters(_))
        && reduction != crate::ObjectReduction::Sum
    {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            "only a sum reads counters",
        ));
    }
    require_type(objects, ValueType::ObjectSet, registers)?;
    require_output(out, ValueType::Int, registers)?;
    state.used_capabilities.insert(Capability::StateQuery);
    Ok((work_price::aggregate(maximum), Flow::Continues))
}

/// A payment's mana operands are bounded and typed, and a payment of any amount only gathers it.
fn verify_pay_cost<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    out: Register,
    cost: &crate::ManaCostOperand,
    payer: Register,
    registers: &mut BTreeMap<u16, ValueType>,
    state: &mut VerifyState<'_, Q, A, C>,
) -> Result<(u64, Flow), VerificationError> {
    if cost.symbols.len() > usize::from(MAXIMUM_BOUNDED_ITEMS) {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            "mana cost has too many symbols",
        ));
    }
    if let Some(generic) = cost.generic {
        require_type(generic, ValueType::Int, registers)?;
    }
    if let Some(of) = cost.of {
        require_type(of, ValueType::Object, registers)?;
    } else if cost.less != 0 {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            "a mana reduction needs the object whose cost it reduces",
        ));
    }
    if cost.any {
        // A generic operand is the greatest amount. It has no place beside
        // printed symbols.
        let printed = (!cost.symbols.is_empty() && cost.generic.is_some())
            || cost.of.is_some()
            || cost.mandatory;
        if printed || !gathers_amount(state.program) {
            return Err(VerificationError::new(
                VerificationErrorKind::InvalidSemanticValue,
                "a payment of any amount is optional and gathers its amount",
            ));
        }
    }
    if cost.repeated {
        let unit = cost
            .symbols
            .iter()
            .any(|symbol| !matches!(symbol, crate::ManaCostSymbol::Generic(0)))
            && cost.of.is_none()
            && !cost.mandatory
            && !cost.any;
        if !unit || !gathers_amount(state.program) {
            return Err(VerificationError::new(
                VerificationErrorKind::InvalidSemanticValue,
                "a repeated payment is optional, has one unit and gathers its number",
            ));
        }
    }
    require_type(payer, ValueType::Player, registers)?;
    require_output(out, ValueType::Bool, registers)?;
    state.used_capabilities.insert(Capability::CostPayment);
    Ok((work_price::COST, Flow::Continues))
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
    if matches!(
        capture_tag,
        crate::GATHERED_CREATURE_TYPES_CAPTURE | crate::GATHERED_COLORS_CAPTURE
    ) && !state.in_iteration
    {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            "a public answer is gathered only in a player visit",
        ));
    }
    if capture_tag == crate::GATHERED_AMOUNT_CAPTURE {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            "only a payment adds to the gathered amount",
        ));
    }
    // A visit of a loop adds to a set that the loop gathers.
    let step = (crate::GATHERED_STEP_CAPTURE
        ..crate::GATHERED_STEP_CAPTURE + crate::GATHERED_STEP_CAPTURES)
        .contains(&capture_tag);
    // A visit adds a set of copies of a player to the amounts.
    let tallied = capture_tag == crate::TALLIED_PLAYERS_CAPTURE;
    let players = capture_tag == crate::GATHERED_PLAYERS_CAPTURE
        || tallied
        || step && capture.value_type == ValueType::PlayerSet;
    let objects = matches!(
        capture_tag,
        crate::GATHERED_OBJECTS_CAPTURE | crate::GATHERED_DISCARDS_CAPTURE
    ) || step && !players;
    if players && capture.value_type != ValueType::PlayerSet
        || objects && capture.value_type != ValueType::ObjectSet
    {
        return Err(VerificationError::new(
            VerificationErrorKind::RegisterTypeMismatch,
            "a gathered capture holds a set",
        ));
    }
    // A visit of a loop over objects adds its one object.
    let item = if tallied {
        ValueType::PlayerSet
    } else if players {
        ValueType::Player
    } else if objects
        && capture_tag != crate::GATHERED_DISCARDS_CAPTURE
        && value.value_type == ValueType::Object
    {
        ValueType::Object
    } else {
        capture.value_type
    };
    require_type(value, item, registers)?;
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
        // Two more inputs name the counters that each card enters with. The
        // player of such a move is the controller of the ability. One more
        // input makes a face-down exile (rule 406.3): the player who may
        // look at the cards, or `false` when no player may.
        let signature = [
            ValueType::ObjectSet,
            ValueType::Region,
            ValueType::Player,
            ValueType::Bool,
            ValueType::Bool,
            ValueType::Int,
            ValueType::Int,
        ];
        let count = if inputs.len() == signature.len() {
            signature.len()
        } else {
            signature.len() - 2
        };
        if inputs.len() == count + 1 && count == signature.len() - 2 {
            require_inputs(&inputs[..count], &signature[..count], registers)?;
            let viewer = &inputs[count..];
            // A literal generic reduction states an effect-defined foretell
            // cost. Its owner may look. Only the implemented price has a
            // public face-down profile (rule 702.143).
            if viewer[0].value_type == ValueType::Int {
                require_inputs(viewer, &[ValueType::Int], registers)?;
                if state.int_constants.get(&viewer[0].index) != Some(&2) {
                    return Err(VerificationError::new(
                        VerificationErrorKind::InvalidSemanticValue,
                        "unsupported foretell reduction",
                    ));
                }
            } else {
                require_inputs(viewer, &[ValueType::Player], registers)
                    .or_else(|_| require_inputs(viewer, &[ValueType::Bool], registers))?;
            }
        } else {
            require_inputs(inputs, &signature[..count], registers)?;
        }
        if !crate::zone_move_arrivals_capture(out)
            .is_some_and(|capture| state.program.captures.contains(&capture))
        {
            return Err(VerificationError::new(
                VerificationErrorKind::UnknownCapture,
                "result-bearing zone move requires its arrival capture",
            ));
        }
        state.used_capabilities.insert(Capability::ZoneMoveProposal);
    } else if out.is_some() && kind == ProposalKind::CounterChange && inputs.len() == 4 {
        // Only a resolution step with a counter receipt can name the
        // player who performs the change. The cursor binds that player.
        use ValueType::{Int, Player, Target};
        require_inputs(inputs, &[Target, Int, Int, Player], registers)?;
        state
            .used_capabilities
            .insert(Capability::CounterChangeProposal);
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
        // A creation keeps the objects it created (614.1a).
        ProposalKind::ZoneMove
        | ProposalKind::DestroyObjects
        | ProposalKind::CreateToken
        | ProposalKind::CreateTokenCopy => ValueType::ObjectSet,
        ProposalKind::CounterChange => ValueType::Int,
        ProposalKind::LifeChange
        | ProposalKind::Draw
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
            | Operation::SelectMatching { .. }
            | Operation::SelectEntering { .. }
            | Operation::CountMoves { .. }
            | Operation::AggregateObjects { .. }
            | Operation::ValidateTarget { .. }
            | Operation::CheckedSubtractFloorZero { .. }
            | Operation::CheckedAdd { .. }
            | Operation::CheckedSubtract { .. }
            | Operation::CompareInt { .. }
            | Operation::CheckedDivide { .. }
            | Operation::CheckedNegate { .. }
            | Operation::CheckedMultiply { .. }
            | Operation::IntegerFunction { .. }
            | Operation::AsTarget { .. } => {}
            Operation::ProposeEvent { .. }
            | Operation::ProposeEventWithResult { .. }
            | Operation::ProposeZoneMoveThen { .. }
            | Operation::Capture { .. }
            | Operation::CalculateCost { .. }
            | Operation::PayCost { .. }
            | Operation::ChooseOutsideCard { .. }
            | Operation::ReplaceDamage { .. }
            | Operation::NativeCall { .. }
            | Operation::ApplyAction { .. }
            | Operation::EmitContribution { .. }
            | Operation::EmitSpellCostAdjustment { .. }
            | Operation::ChangeSpell { .. }
            | Operation::EmitPlayPermission { .. }
            | Operation::EmitProtection { .. }
            | Operation::EmitProhibition { .. }
            | Operation::EmitGraveyardExile { .. }
            | Operation::EmitDamageRule { .. }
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
    // A loop that counts adds to a total from outside its block. Only this
    // form writes a register again.
    if matches!(operation, Operation::CheckedAdd { out, left, .. } if out == left) {
        require_type(left, ValueType::Int, registers)?;
        require_type(right, ValueType::Int, registers)?;
        return Ok((work_price::INTEGER, Flow::Continues));
    }
    require_type(left, ValueType::Int, registers)?;
    require_type(right, ValueType::Int, registers)?;
    require_output(out, output_type, registers)?;
    Ok((work_price::INTEGER, Flow::Continues))
}

fn verify_integer_function(
    out: Register,
    function: crate::IntegerFunction,
    inputs: &[Register],
    registers: &mut BTreeMap<u16, ValueType>,
) -> Result<(u64, Flow), VerificationError> {
    let expected = function.input_types();
    if inputs.len() != expected.len() {
        return Err(VerificationError::new(
            VerificationErrorKind::RegisterTypeMismatch,
            "a number function has a fixed number of inputs",
        ));
    }
    for (input, expected) in inputs.iter().zip(expected) {
        require_type(*input, *expected, registers)?;
    }
    require_output(out, function.result_type(), registers)?;
    // The primality test makes at most the square root of its bound of
    // divisions.
    let work = match function {
        crate::IntegerFunction::IsPrime => work_price::PRIME_TEST,
        crate::IntegerFunction::Power | crate::IntegerFunction::Choose => work_price::INTEGER,
    };
    Ok((work, Flow::Continues))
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
    if !kind.operands_agree(inputs, &state.int_constants) {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            format!("the operands of {kind:?} do not agree"),
        ));
    }
    if kind.repeats_program() {
        if state.in_iteration {
            return Err(VerificationError::new(
                VerificationErrorKind::ProposalNotAllowed,
                "a loop cannot go back to the start of its program",
            ));
        }
        state.repeats = true;
    }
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
    let outer = std::mem::replace(&mut state.in_iteration, true);
    let visit = state
        .loop_outer
        .replace(registers.keys().copied().collect());
    let (body_work, _) = verify_operations(operations, &mut body_scope, state, depth + 1)?;
    state.in_iteration = outer;
    state.loop_outer = visit;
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
            "a simultaneous block must contain at least one proposal that a batch can hold",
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum SimultaneousKind<A> {
    Proposal(ProposalKind),
    Action(A),
}

fn simultaneous_operations_are_homogeneous<
    Q: ProgramQuery<A>,
    A: ProgramAction,
    C: ProgramContribution,
>(
    operations: &[Operation<Q, A, C>],
    expected: &mut Option<SimultaneousKind<A>>,
) -> Result<(), VerificationError> {
    for operation in operations {
        match operation {
            Operation::ProposeEvent {
                kind:
                    kind @ (ProposalKind::ZoneMove
                    | ProposalKind::Damage
                    | ProposalKind::CounterChange
                    | ProposalKind::LifeChange
                    | ProposalKind::CreateToken
                    | ProposalKind::CreateTokenCopy),
                inputs,
                ..
            } => {
                // A batch holds the copies of one source with a count. The
                // copies of a set and attacking copies have no batch form.
                if *kind == ProposalKind::CreateTokenCopy
                    && !(matches!(inputs.len(), 4 | 5) && inputs[0].value_type == ValueType::Object)
                {
                    return Err(VerificationError::new(
                        VerificationErrorKind::InvalidSimultaneousOperation,
                        "a simultaneous block copies one object into tokens that do not attack",
                    ));
                }
                let item = SimultaneousKind::Proposal(*kind);
                if expected.is_some_and(|previous| previous != item) {
                    return Err(VerificationError::new(
                        VerificationErrorKind::InvalidSimultaneousOperation,
                        "a simultaneous block cannot mix proposal kinds",
                    ));
                }
                *expected = Some(item);
            }
            Operation::ApplyAction { kind, .. } if kind.batches_simultaneously() => {
                let item = SimultaneousKind::Action(*kind);
                if expected.is_some_and(|previous| previous != item) {
                    return Err(VerificationError::new(
                        VerificationErrorKind::InvalidSimultaneousOperation,
                        "a simultaneous block cannot mix proposal kinds",
                    ));
                }
                *expected = Some(item);
            }
            Operation::ProposeEvent { .. }
            | Operation::ProposeEventWithResult { .. }
            | Operation::ProposeZoneMoveThen { .. }
            | Operation::Capture { .. }
            | Operation::CalculateCost { .. }
            | Operation::PayCost { .. }
            | Operation::ChooseOutsideCard { .. }
            | Operation::ReplaceDamage { .. }
            | Operation::NativeCall { .. }
            | Operation::ApplyAction { .. }
            | Operation::EmitContribution { .. }
            | Operation::EmitSpellCostAdjustment { .. }
            | Operation::ChangeSpell { .. }
            | Operation::EmitPlayPermission { .. }
            | Operation::EmitProtection { .. }
            | Operation::EmitProhibition { .. }
            | Operation::EmitGraveyardExile { .. }
            | Operation::EmitDamageRule { .. }
            | Operation::EmitRestriction { .. }
            | Operation::Simultaneous { .. }
            | Operation::Return
            | Operation::Fail { .. } => {
                return Err(VerificationError::new(
                    VerificationErrorKind::InvalidSimultaneousOperation,
                    "simultaneous blocks support only data operations, choices and homogeneous zone-move, damage, counter-change, life-change, token creation proposals or batched game-loss actions",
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
            | Operation::SelectMatching { .. }
            | Operation::SelectEntering { .. }
            | Operation::CountMoves { .. }
            | Operation::AggregateObjects { .. }
            | Operation::ValidateTarget { .. }
            | Operation::CheckedSubtractFloorZero { .. }
            | Operation::CheckedAdd { .. }
            | Operation::CheckedSubtract { .. }
            | Operation::CompareInt { .. }
            | Operation::CheckedDivide { .. }
            | Operation::CheckedNegate { .. }
            | Operation::CheckedMultiply { .. }
            | Operation::IntegerFunction { .. }
            | Operation::AsTarget { .. } => {}
        }
    }
    Ok(())
}

#[path = "verify_predicate.rs"]
mod predicate;
#[path = "verify_spell_change.rs"]
mod spell_change;
pub use predicate::verify_predicate_inputs;
#[path = "verify_selector.rs"]
mod selector;

const fn decision_result_type(kind: DecisionKind) -> ValueType {
    match kind {
        DecisionKind::ChooseOne => ValueType::Target,
        DecisionKind::ChooseMany => ValueType::TargetSet,
        DecisionKind::Order => ValueType::ObjectSet,
        DecisionKind::Divide
        | DecisionKind::LandType
        | DecisionKind::CardType
        | DecisionKind::Branch => ValueType::Int,
        DecisionKind::NameValue => ValueType::Definition,
        DecisionKind::NameCard => ValueType::CardName,
        DecisionKind::Color => ValueType::Color,
        DecisionKind::Player | DecisionKind::PlayerAtRandom => ValueType::Player,
        DecisionKind::Boolean => ValueType::Bool,
        DecisionKind::BasicLandType => ValueType::BasicLandType,
        DecisionKind::CounterKind => ValueType::CounterKind,
        DecisionKind::CreatureType => ValueType::Subtype,
    }
}

const fn capture_allowed(kind: ProgramKind, capture: CaptureKind) -> bool {
    match kind {
        ProgramKind::TriggerCondition | ProgramKind::TriggerEventCondition => matches!(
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
        | ProgramKind::TriggerEventCondition
        | ProgramKind::ContinuousContribution
        | ProgramKind::ProjectionContribution => false,
    }
}

/// Whether the program has the capture that holds a paid amount.
fn gathers_amount<Q, A, C>(program: &Program<Q, A, C>) -> bool {
    program.captures.iter().any(|capture| {
        capture.tag == crate::GATHERED_AMOUNT_CAPTURE && capture.value_type == ValueType::Int
    })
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
    } else if kind == RestrictionKind::ReplaceDraw {
        if !crate::DrawRule::has_arity(inputs.len()) {
            return Err(VerificationError::new(
                VerificationErrorKind::ArityMismatch,
                "a draw rule states its players, its option and its steps",
            ));
        }
        for input in inputs {
            require_type(*input, ValueType::Int, registers)?;
        }
    } else if matches!(
        kind,
        RestrictionKind::SelfSpellCostReductionIfTargetMatches
            | RestrictionKind::SelfSpellCostIncreaseIfTargetMatches
    ) && inputs.len() == 2
    {
        // The second operand names what a target that is no permanent is.
        require_inputs(inputs, &[ValueType::Int; 2], registers)?;
    } else {
        require_inputs(inputs, kind.inputs(), registers)?;
    }
    if let Some(capability) = kind.required_capability_for() {
        state.used_capabilities.insert(capability);
    }
    Ok((work_price::EMISSION, Flow::Continues))
}

/// A permission reads subtype words and, for a static choice, its source.
fn verify_play_permission<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    permission: crate::PlayPermission,
    predicate: Option<&crate::ObjectPredicate>,
    inputs: &[Register],
    registers: &BTreeMap<u16, ValueType>,
    state: &mut VerifyState<'_, Q, A, C>,
) -> Result<(u64, Flow), VerificationError> {
    let granted = matches!(permission.cards, crate::PlayPermissionCards::Granted);
    let kind_matches = if granted {
        matches!(
            state.program.kind,
            ProgramKind::Resolution | ProgramKind::TriggerResolution
        )
    } else {
        state.program.kind == ProgramKind::ContinuousContribution
    };
    if !kind_matches {
        return Err(VerificationError::new(
            VerificationErrorKind::RestrictionProgramKindMismatch,
            "EmitPlayPermission states a static permission or grants one as it resolves",
        ));
    }
    if !permission.is_supported() {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            "a play permission names a supported zone and use",
        ));
    }
    let operands = if granted {
        // The effect of each use of the grant names its ability last.
        let inputs = match inputs.split_last() {
            Some((last, rest)) if registers.get(&last.index) == Some(&ValueType::Ability) => rest,
            Some(_) | None => inputs,
        };
        // A cost change of the grant states its code before that.
        let inputs = match inputs.split_last() {
            Some((last, rest)) if registers.get(&last.index) == Some(&ValueType::Int) => rest,
            Some(_) | None => inputs,
        };
        let [words @ .., cards, player, duration] = inputs else {
            return Err(VerificationError::new(
                VerificationErrorKind::InvalidSemanticValue,
                "a granted play permission reads cards, a player and a duration",
            ));
        };
        require_type(*cards, ValueType::ObjectSet, registers)?;
        require_type(*player, ValueType::Player, registers)?;
        require_type(*duration, ValueType::Duration, registers)?;
        words
    } else {
        inputs
    };
    let words = if let [words @ .., source] = operands
        && source.value_type == ValueType::Object
        && state.program.parameters.as_slice() == [*source]
        && predicate.is_some_and(|test| permission.binds_creature_choice(test, words.len()))
    {
        words
    } else {
        operands
    };
    for input in words {
        require_type(*input, ValueType::Subtype, registers)?;
    }
    if let Some(predicate) = predicate {
        self::predicate::verify(predicate, operands, registers)?;
    } else if !operands.is_empty() {
        return Err(VerificationError::new(
            VerificationErrorKind::ArityMismatch,
            "a play permission without a predicate reads no inputs",
        ));
    }
    Ok((work_price::EMISSION, Flow::Continues))
}

/// A change of a cost whose predicate reads only subtype words.
fn verify_spell_cost_adjustment<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    predicate: Option<&crate::ObjectPredicate>,
    inputs: &[Register],
    changes: bool,
    registers: &BTreeMap<u16, ValueType>,
    state: &mut VerifyState<'_, Q, A, C>,
) -> Result<(u64, Flow), VerificationError> {
    if state.program.kind != ProgramKind::ContinuousContribution {
        return Err(VerificationError::new(
            VerificationErrorKind::RestrictionProgramKindMismatch,
            "EmitSpellCostAdjustment requires a ContinuousContribution program",
        ));
    }
    if !changes {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            "a spell cost adjustment has a positive amount",
        ));
    }
    require_words_then_number(inputs, &state.program.parameters, registers)?;
    if let Some(predicate) = predicate {
        self::predicate::verify(predicate, inputs, registers)?;
    } else if !inputs.is_empty() {
        return Err(VerificationError::new(
            VerificationErrorKind::ArityMismatch,
            "a spell cost adjustment without a predicate reads no inputs",
        ));
    }
    state.used_capabilities.insert(Capability::CostCalculation);
    Ok((work_price::EMISSION, Flow::Continues))
}

/// A quality whose inputs are all subtype words.
fn verify_protection<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    quality: &crate::ObjectPredicate,
    inputs: &[Register],
    registers: &BTreeMap<u16, ValueType>,
    state: &mut VerifyState<'_, Q, A, C>,
) -> Result<(u64, Flow), VerificationError> {
    if state.program.kind != ProgramKind::ContinuousContribution {
        return Err(VerificationError::new(
            VerificationErrorKind::RestrictionProgramKindMismatch,
            "EmitProtection requires a ContinuousContribution program",
        ));
    }
    for input in inputs {
        let Some(actual) = registers.get(&input.index) else {
            return Err(VerificationError::new(
                VerificationErrorKind::UninitializedRegister,
                format!("r{} is not initialized", input.index),
            ));
        };
        if !matches!(
            actual,
            ValueType::Subtype | ValueType::Object | ValueType::Player
        ) || input.value_type != *actual
        {
            return Err(VerificationError::new(
                VerificationErrorKind::RegisterTypeMismatch,
                format!("r{} is {actual:?}, expected no other input", input.index),
            ));
        }
    }
    // An empty conjunction is "everything" (rule 702.16j). It reads nothing.
    let everything = inputs.is_empty()
        && matches!(quality, crate::ObjectPredicate::All(members) if members.is_empty());
    if !everything {
        self::predicate::verify(quality, inputs, registers)?;
    }
    Ok((work_price::EMISSION, Flow::Continues))
}

/// A damage rule reads subtype words and the parameters that bind its
/// controller and its source.
fn verify_graveyard_exile<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    predicate: Option<&crate::ObjectPredicate>,
    inputs: &[Register],
    registers: &BTreeMap<u16, ValueType>,
    state: &mut VerifyState<'_, Q, A, C>,
) -> Result<(u64, Flow), VerificationError> {
    if state.program.kind != ProgramKind::ContinuousContribution {
        return Err(VerificationError::new(
            VerificationErrorKind::RestrictionProgramKindMismatch,
            "EmitGraveyardExile requires a ContinuousContribution program",
        ));
    }
    if let Some(predicate) = predicate {
        self::predicate::verify(predicate, inputs, registers)?;
    } else if !inputs.is_empty() {
        return Err(VerificationError::new(
            VerificationErrorKind::ArityMismatch,
            "a graveyard replacement without a predicate reads no inputs",
        ));
    }
    Ok((work_price::EMISSION, Flow::Continues))
}

fn verify_damage_rule<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    rule: &crate::DamageRule<Register>,
    registers: &BTreeMap<u16, ValueType>,
    state: &mut VerifyState<'_, Q, A, C>,
) -> Result<(u64, Flow), VerificationError> {
    if state.program.kind != ProgramKind::ContinuousContribution {
        return Err(VerificationError::new(
            VerificationErrorKind::RestrictionProgramKindMismatch,
            "EmitDamageRule requires a ContinuousContribution program",
        ));
    }
    if !rule.is_valid() {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            "a damage rule needs a recipient and a change",
        ));
    }
    for input in rule.inputs() {
        let bound = state.program.parameters.contains(input)
            && matches!(input.value_type, ValueType::Player | ValueType::Object);
        let expected = if bound {
            input.value_type
        } else {
            ValueType::Subtype
        };
        require_type(*input, expected, registers)?;
    }
    for event in &rule.events {
        for party in std::iter::once(&event.source).chain(&event.objects) {
            match party {
                crate::DamageParty::Any
                | crate::DamageParty::Host
                | crate::DamageParty::OfThosePlayers => {}
                crate::DamageParty::Described { predicate, inputs } => {
                    self::predicate::verify(predicate, inputs, registers)?;
                }
            }
        }
    }
    Ok((work_price::EMISSION, Flow::Continues))
}

/// A spell or block prohibition reads subtype words and its source. The other
/// acts describe no object.
fn verify_prohibition<Q: ProgramQuery<A>, A: ProgramAction, C: ProgramContribution>(
    act: crate::ProhibitedAct,
    predicate: Option<&crate::ObjectPredicate>,
    inputs: &[Register],
    registers: &BTreeMap<u16, ValueType>,
    state: &mut VerifyState<'_, Q, A, C>,
) -> Result<(u64, Flow), VerificationError> {
    if state.program.kind != ProgramKind::ContinuousContribution {
        return Err(VerificationError::new(
            VerificationErrorKind::RestrictionProgramKindMismatch,
            "EmitProhibition requires a ContinuousContribution program",
        ));
    }
    let shape = match act {
        crate::ProhibitedAct::BlockAffected
        | crate::ProhibitedAct::Block
        | crate::ProhibitedAct::BlockByAffected
        | crate::ProhibitedAct::DragsAttackers
        | crate::ProhibitedAct::AttackNeedsCompanion
        | crate::ProhibitedAct::BlockNeedsCompanion
        | crate::ProhibitedAct::RequireBlockBy { .. }
        | crate::ProhibitedAct::Live(..)
        | crate::ProhibitedAct::Tax(..)
        | crate::ProhibitedAct::KeptFromColoredSpells { .. }
        | crate::ProhibitedAct::AttachOnlyTo => predicate.is_some(),
        crate::ProhibitedAct::CastSpell(_)
        | crate::ProhibitedAct::CounterSpell(_)
        | crate::ProhibitedAct::CastSpellOutsideSorceryTiming(_)
        | crate::ProhibitedAct::CastSpellOutsideOwnTurn(_)
        | crate::ProhibitedAct::Activate(_, Some(_))
        | crate::ProhibitedAct::LiftActivationLimit(..)
        | crate::ProhibitedAct::CastAnotherSpell(_)
        | crate::ProhibitedAct::PlayLand(_)
        | crate::ProhibitedAct::SpendAsAny(..)
        | crate::ProhibitedAct::UntapStep
        | crate::ProhibitedAct::EntersUntapped
        | crate::ProhibitedAct::EntersUntappedUnderOpponent
        | crate::ProhibitedAct::EntersUntappedUnderController
        | crate::ProhibitedAct::EntersTapped
        | crate::ProhibitedAct::EntersTappedUnderOpponent
        | crate::ProhibitedAct::EntersTappedUnderController
        | crate::ProhibitedAct::EntersUncastExiled
        | crate::ProhibitedAct::CountsAsNamed
        | crate::ProhibitedAct::EnterBattlefieldFrom(_)
        | crate::ProhibitedAct::SacrificeForSpell(_)
        | crate::ProhibitedAct::SacrificeForAbility(_)
        | crate::ProhibitedAct::BeTargeted(_) => predicate.is_some() || inputs.is_empty(),
        crate::ProhibitedAct::GainLife(_)
        | crate::ProhibitedAct::LoseLife(_)
        | crate::ProhibitedAct::ChangeLife(_)
        | crate::ProhibitedAct::LoseGame(_)
        | crate::ProhibitedAct::WinGame(_)
        | crate::ProhibitedAct::Activate(_, None)
        | crate::ProhibitedAct::Crew
        | crate::ProhibitedAct::LegendRule
        | crate::ProhibitedAct::DamageRemoval
        | crate::ProhibitedAct::IgnoredHexproof
        | crate::ProhibitedAct::EvasionOfRecipient(_)
        | crate::ProhibitedAct::EvasionAgainstRecipient(_)
        | crate::ProhibitedAct::UntapInOtherSteps
        | crate::ProhibitedAct::Change(_)
        | crate::ProhibitedAct::PaysWithToughness(_)
        | crate::ProhibitedAct::RequireTwoBlockers
        | crate::ProhibitedAct::AttackedAtMost(_)
        | crate::ProhibitedAct::DeclaredAtMost(_)
        | crate::ProhibitedAct::MayExert
        | crate::ProhibitedAct::DemandsAttack { .. }
        | crate::ProhibitedAct::TargetedInGraveyards
        | crate::ProhibitedAct::DamageUnpreventable { .. }
        | crate::ProhibitedAct::ReceiveCounters(_)
        | crate::ProhibitedAct::KeepsCounters(_)
        | crate::ProhibitedAct::GetCounters(_)
        | crate::ProhibitedAct::GetPoisonCounters(_)
        | crate::ProhibitedAct::Draw(_)
        | crate::ProhibitedAct::SearchLibraries(_)
        | crate::ProhibitedAct::MadeToSacrifice(_)
        | crate::ProhibitedAct::MadeToDiscard(_)
        | crate::ProhibitedAct::PayLifeForSpell(_)
        | crate::ProhibitedAct::PayLifeForAbility(_)
        | crate::ProhibitedAct::PayLifeForNonManaAbility(_)
        | crate::ProhibitedAct::HaveKeyword(_) => predicate.is_none() && inputs.is_empty(),
        crate::ProhibitedAct::ByPlayer(rule) => {
            predicate.is_some() == rule.reads_permanents()
                && (predicate.is_some() || inputs.len() == usize::from(rule.reads_number()))
        }
        crate::ProhibitedAct::ReplaceCount => inputs.len() >= crate::CountRule::OPERANDS,
    };
    if !shape {
        return Err(VerificationError::new(
            VerificationErrorKind::ArityMismatch,
            "a prohibition has the operands of another act",
        ));
    }
    if matches!(
        act,
        crate::ProhibitedAct::Block
            | crate::ProhibitedAct::Live(..)
            | crate::ProhibitedAct::Tax(..)
            | crate::ProhibitedAct::KeptFromColoredSpells { .. }
    ) {
        verify_group_block_inputs(predicate, inputs, registers)?;
        return Ok((work_price::EMISSION, Flow::Continues));
    }
    if matches!(
        act,
        crate::ProhibitedAct::BlockAffected
            | crate::ProhibitedAct::BlockByAffected
            | crate::ProhibitedAct::DragsAttackers
            | crate::ProhibitedAct::AttackNeedsCompanion
            | crate::ProhibitedAct::BlockNeedsCompanion
            | crate::ProhibitedAct::RequireBlockBy { .. }
            | crate::ProhibitedAct::ReplaceCount
    ) {
        // A count rule can also test the identity of its source.
        let source = matches!(act, crate::ProhibitedAct::ReplaceCount);
        require_block_rule_inputs(inputs, &state.program.parameters, registers, source)?;
    } else if matches!(act, crate::ProhibitedAct::ByPlayer(rule) if rule.reads_number()) {
        // The one operand is the count that the rule names.
        for input in inputs {
            require_type(*input, ValueType::Int, registers)?;
        }
    } else {
        require_words_then_source(inputs, &state.program.parameters, registers)?;
    }
    // The operands of a count rule follow the inputs that its predicate reads.
    let read = if matches!(act, crate::ProhibitedAct::ReplaceCount) {
        &inputs[..inputs.len() - crate::CountRule::OPERANDS]
    } else {
        inputs
    };
    if let Some(predicate) = predicate {
        self::predicate::verify(predicate, read, registers)?;
    }
    Ok((work_price::EMISSION, Flow::Continues))
}

/// Subtype words, the controller of the source and numbers that the program
/// reads (rule 509.1b). The decoder of the block rules holds which reads.
fn require_block_rule_inputs(
    inputs: &[Register],
    parameters: &[Register],
    registers: &BTreeMap<u16, ValueType>,
    source: bool,
) -> Result<(), VerificationError> {
    for input in inputs {
        let expected =
            if parameters.contains(input) && source && input.value_type == ValueType::Object {
                ValueType::Object
            } else if parameters.contains(input) {
                ValueType::Player
            } else if input.value_type == ValueType::Int {
                ValueType::Int
            } else {
                ValueType::Subtype
            };
        require_type(*input, expected, registers)?;
    }
    Ok(())
}

/// Subtype words and captured values. A creation captures a player as a
/// target address, which the predicate reads as that player, and an object or
/// a number as itself.
fn verify_group_block_inputs(
    predicate: Option<&crate::ObjectPredicate>,
    inputs: &[Register],
    registers: &BTreeMap<u16, ValueType>,
) -> Result<(), VerificationError> {
    let mut types = Vec::with_capacity(inputs.len());
    for input in inputs {
        require_type(*input, input.value_type, registers)?;
        types.push(match input.value_type {
            ValueType::Target => ValueType::Player,
            other => other,
        });
    }
    if let Some(predicate) = predicate {
        self::predicate::verify_predicate_inputs(predicate, &types)?;
    }
    Ok(())
}

/// Subtype words, then at most one number that a rule with parameters
/// computed before them.
fn require_words_then_number(
    inputs: &[Register],
    parameters: &[Register],
    registers: &BTreeMap<u16, ValueType>,
) -> Result<(), VerificationError> {
    if let [words @ .., number] = inputs
        && number.value_type == ValueType::Int
        && !parameters.is_empty()
    {
        require_type(*number, ValueType::Int, registers)?;
        return require_words_then_rule(words, parameters, registers);
    }
    require_words_then_rule(inputs, parameters, registers)
}

/// Subtype words, then the parameters that bind the permanent of a rule and
/// its controller, each at most once, as the predicate reads them.
fn require_words_then_rule(
    inputs: &[Register],
    parameters: &[Register],
    registers: &BTreeMap<u16, ValueType>,
) -> Result<(), VerificationError> {
    let words = inputs
        .iter()
        .take_while(|input| !parameters.contains(input))
        .count();
    let (words, bound) = inputs.split_at(words);
    let typed = |value_type| {
        bound
            .iter()
            .filter(|input| input.value_type == value_type)
            .count()
    };
    if typed(ValueType::Object) > 1
        || typed(ValueType::Player) > 1
        || typed(ValueType::Object) + typed(ValueType::Player) != bound.len()
        || !bound.iter().all(|input| parameters.contains(input))
    {
        return Err(VerificationError::new(
            VerificationErrorKind::ArityMismatch,
            "a rule binds at most its source and its controller",
        ));
    }
    for input in bound {
        require_type(*input, input.value_type, registers)?;
    }
    for input in words {
        require_type(*input, ValueType::Subtype, registers)?;
    }
    Ok(())
}

/// Subtype words, then at most the parameter that binds the permanent whose
/// entry choice the predicate reads (607.2d).
fn require_words_then_source(
    inputs: &[Register],
    parameters: &[Register],
    registers: &BTreeMap<u16, ValueType>,
) -> Result<(), VerificationError> {
    let words = match inputs.split_last() {
        Some((source, words))
            if parameters.contains(source) && source.value_type == ValueType::Object =>
        {
            require_type(*source, ValueType::Object, registers)?;
            words
        }
        _ => inputs,
    };
    for input in words {
        // "Your opponents" names the controller that the program takes.
        if parameters.contains(input) && input.value_type == ValueType::Player {
            require_type(*input, ValueType::Player, registers)?;
        } else {
            require_type(*input, ValueType::Subtype, registers)?;
        }
    }
    Ok(())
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
    // The command region of one player is their deck: a planar, scheme or
    // Attraction deck (rules 901.3 and 904.3).
    if kind != RegionKind::Command && player_scoped != owner.is_some() {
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
            && require_inputs(inputs, &[ValueType::Object, ValueType::Player], registers).is_err()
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
    // A target in the fifth input is the attacking creature that the tokens
    // enter blocking (rule 509.4).
    if kind == ProposalKind::CreateToken
        && inputs.len() == 5
        && inputs[4].value_type == ValueType::Target
    {
        require_inputs(
            inputs,
            &[
                ValueType::Definition,
                ValueType::Player,
                ValueType::Int,
                ValueType::Bool,
                ValueType::Target,
            ],
            registers,
        )?;
        capabilities.insert(Capability::CreateTokenProposal);
        return Ok(());
    }
    // A player in the fifth input is the player that the tokens enter
    // attacking, and the sixth says whether that player's planeswalkers serve
    // too (rule 508.4).
    if kind == ProposalKind::CreateToken
        && inputs.len() == 6
        && inputs[4].value_type == ValueType::Player
    {
        require_inputs(
            inputs,
            &[
                ValueType::Definition,
                ValueType::Player,
                ValueType::Int,
                ValueType::Bool,
                ValueType::Player,
                ValueType::Bool,
            ],
            registers,
        )?;
        capabilities.insert(Capability::CreateTokenProposal);
        return Ok(());
    }
    // A seventh input is a toughness that differs from the sixth.
    if kind == ProposalKind::CreateToken && inputs.len() == 7 {
        require_inputs(
            inputs,
            &[
                ValueType::Definition,
                ValueType::Player,
                ValueType::Int,
                ValueType::Bool,
                ValueType::Bool,
                ValueType::Int,
                ValueType::Int,
            ],
            registers,
        )?;
        capabilities.insert(Capability::CreateTokenProposal);
        return Ok(());
    }
    // The sixth input is the power and toughness a token is created with.
    if kind == ProposalKind::CreateToken && inputs.len() == 6 {
        require_inputs(
            inputs,
            &[
                ValueType::Definition,
                ValueType::Player,
                ValueType::Int,
                ValueType::Bool,
                ValueType::Bool,
                ValueType::Int,
            ],
            registers,
        )?;
        capabilities.insert(Capability::CreateTokenProposal);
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
        // An object source takes a count, then optionally the tapped and
        // attacking entry flags. A set of sources takes the same, and each
        // member is copied.
        // A set of stated defenders takes the place of the attacking flag.
        // The proposal returns one set containing every actual creation.
        ProposalKind::CreateTokenCopy
            if inputs.len() == 6 && inputs[5].value_type == ValueType::PlayerSet =>
        {
            let mut types = [
                ValueType::Object,
                ValueType::Definition,
                ValueType::Player,
                ValueType::Int,
                ValueType::Bool,
                ValueType::PlayerSet,
            ];
            if inputs[0].value_type == ValueType::ObjectSet {
                types[0] = ValueType::ObjectSet;
            }
            require_inputs(inputs, &types, registers)?;
            capabilities.insert(Capability::CreateTokenProposal);
            return Ok(());
        }
        // A computed exception requires both signed values after both flags.
        ProposalKind::CreateTokenCopy if matches!(inputs.len(), 4..=6 | 8) => {
            let forms =
                if inputs.first().map(|input| input.value_type) == Some(ValueType::ObjectSet) {
                    COPY_SET_INPUTS
                } else {
                    COPY_OBJECT_INPUTS
                };
            (
                forms.get(..inputs.len()).unwrap_or(forms),
                Capability::CreateTokenProposal,
            )
        }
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

const COPY_OBJECT_INPUTS: &[ValueType] = &[
    ValueType::Object,
    ValueType::Definition,
    ValueType::Player,
    ValueType::Int,
    ValueType::Bool,
    ValueType::Bool,
    ValueType::Int,
    ValueType::Int,
];

const COPY_SET_INPUTS: &[ValueType] = &[
    ValueType::ObjectSet,
    ValueType::Definition,
    ValueType::Player,
    ValueType::Int,
    ValueType::Bool,
    ValueType::Bool,
    ValueType::Int,
    ValueType::Int,
];

/// A count of this turn's moves reads public facts only, and only atoms that a
/// recorded fact answers.
fn verify_count_moves(
    moves: crate::HistoryMoveQuery,
    predicate: Option<&crate::ObjectPredicate>,
    inputs: &[Register],
    registers: &BTreeMap<u16, ValueType>,
) -> Result<(), VerificationError> {
    let unnamed = moves.event == crate::HistoryEvent::DamageTaken
        && !matches!(predicate, Some(crate::ObjectPredicate::SameObject(_)));
    if !moves.is_public()
        || !moves.pairs()
        || unnamed
        || predicate.is_some_and(|predicate| !moves.answers(predicate))
    {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            "the rules history cannot answer this count",
        ));
    }
    // The last input of a position is its spell, which no predicate reads.
    let inputs = if moves.reduction == crate::HistoryReduction::Position {
        let Some((spell, rest)) = inputs.split_last() else {
            return Err(VerificationError::new(
                VerificationErrorKind::ArityMismatch,
                "a position names its spell",
            ));
        };
        require_inputs(std::slice::from_ref(spell), &[ValueType::Object], registers)?;
        rest
    } else if matches!(
        moves.event,
        crate::HistoryEvent::AttackOnPlayer
            | crate::HistoryEvent::DamageDealt {
                to: crate::DamagedRole::ThePlayer,
                ..
            }
    ) {
        let Some((player, rest)) = inputs.split_last() else {
            return Err(VerificationError::new(
                VerificationErrorKind::ArityMismatch,
                "a count about one player names that player",
            ));
        };
        require_inputs(
            std::slice::from_ref(player),
            &[ValueType::Player],
            registers,
        )?;
        rest
    } else {
        inputs
    };
    match predicate {
        Some(predicate) => self::predicate::verify(predicate, inputs, registers),
        None if inputs.is_empty() => Ok(()),
        None => Err(VerificationError::new(
            VerificationErrorKind::ArityMismatch,
            "a count without a predicate reads no input",
        )),
    }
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
#[path = "verify_predicate_tests.rs"]
mod predicate_tests;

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
