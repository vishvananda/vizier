use std::collections::BTreeSet;

use vizier_content_magic::TokenDefId;
use vizier_core::{EventSeq, PlayerId};
use vizier_rules::{
    CONTINUATION_VERSION, IR_VERSION, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, Register, ValueType, VerificationReport,
};

use super::boundary::{BoundaryEdge, BoundaryOccurrence, BoundaryTransition};
use super::evaluator::{EvaluationError, RuntimeValue, evaluate_verified};
use super::{EngineFault, MagicEngine};
use crate::state::{MagicEventKind, ObjectReference, ScheduledPart, StepKind, TurnId};

pub(crate) fn token_creations(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    count: u16,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    super::token_creation::plan(engine, source, controller, definition, count)
}

pub(crate) fn next_end_step_mutations(
    engine: &MagicEngine,
    caused_by: EventSeq,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let transition = BoundaryTransition {
        occurrences: smallvec::smallvec![BoundaryOccurrence {
            edge: BoundaryEdge::Start,
            part: ScheduledPart::Step(StepKind::End),
            turn: TurnId(1),
            active_player: Some(PlayerId(1)),
        }],
    };
    super::schedule::boundary_mutations(
        &engine.state,
        &engine.pack,
        &engine.characteristic_rules,
        &transition,
        caused_by,
    )
}

pub(crate) struct VerifiedLimitIrProbe {
    program: Program,
    verification: VerificationReport,
    parameters: Vec<RuntimeValue>,
}

/// Benchmark convenience: choose catalog order, then use the production placement planner.
pub(crate) fn trigger_placement_mutations(
    engine: &MagicEngine,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if let Some((player, candidates)) = super::trigger_placement::order_candidates(&engine.state) {
        return super::trigger_placement::ordered_event(&engine.state, player, &candidates)
            .map(|event| vec![event])
            .ok_or(EngineFault::InvalidInFlightChoices);
    }
    super::trigger_placement::next_events(&engine.state, engine.query_environment())
}

pub(crate) struct VerifiedLimitIrInput(Vec<RuntimeValue>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VerifiedLimitIrShape {
    pub(crate) bounded_items: usize,
    pub(crate) worst_case_work: u64,
    pub(crate) register_count: usize,
    pub(crate) continuation_count: usize,
}

pub(crate) fn verified_limit_ir_probe(
    engine: &MagicEngine,
) -> Result<VerifiedLimitIrProbe, String> {
    let collection = Register::new(0, ValueType::PlayerSet);
    let item = Register::new(1, ValueType::Player);
    let scratch = Register::new(2, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![collection],
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ForEach {
                collection,
                item,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ConstInt {
                    out: scratch,
                    value: 0,
                }],
            },
            Operation::Return,
        ],
    };
    let verification = engine
        .card_pack()
        .ruleset()
        .verify(&program)
        .map_err(|error| format!("verified-limit IR: {error}"))?;
    let parameters = vec![RuntimeValue::PlayerSet(
        (0..MAXIMUM_BOUNDED_ITEMS)
            .map(|index| PlayerId(u32::from(index) + 1))
            .collect(),
    )];
    Ok(VerifiedLimitIrProbe {
        program,
        verification,
        parameters,
    })
}

pub(crate) fn verified_limit_ir_shape(probe: &VerifiedLimitIrProbe) -> VerifiedLimitIrShape {
    VerifiedLimitIrShape {
        bounded_items: usize::from(MAXIMUM_BOUNDED_ITEMS),
        worst_case_work: probe.verification.worst_case_work,
        register_count: probe.verification.register_count,
        continuation_count: probe.verification.continuation_count,
    }
}

pub(crate) fn prepare_verified_limit_ir_input(
    probe: &VerifiedLimitIrProbe,
) -> VerifiedLimitIrInput {
    VerifiedLimitIrInput(probe.parameters.clone())
}

pub(crate) fn evaluate_verified_limit_ir(
    engine: &MagicEngine,
    probe: &VerifiedLimitIrProbe,
    input: VerifiedLimitIrInput,
) -> Result<usize, String> {
    evaluate_verified(
        &engine.rules_query(),
        engine.card_pack().ruleset(),
        &probe.program,
        probe.verification,
        input.0,
    )
    .map(|effects| effects.len())
    .map_err(|error| format!("verified-limit IR evaluation: {error}"))
}

pub(crate) fn verified_limit_ir_rejects_oversize(
    engine: &MagicEngine,
    probe: &VerifiedLimitIrProbe,
) -> bool {
    let values = (0..=MAXIMUM_BOUNDED_ITEMS)
        .map(|index| PlayerId(u32::from(index) + 1))
        .collect();
    matches!(
        evaluate_verified(
            &engine.rules_query(),
            engine.card_pack().ruleset(),
            &probe.program,
            probe.verification,
            vec![RuntimeValue::PlayerSet(values)],
        ),
        Err(EvaluationError::SelectionBoundExceeded { .. })
    )
}
