#[path = "evaluator_player_extremes.rs"]
mod player_extremes;
#[path = "evaluator_query_boolean.rs"]
mod query_boolean;
#[path = "evaluator_query_kinds.rs"]
mod query_kinds;
use crate::state::{EvaluatedProposal, EvaluatedZoneMove};
use query_kinds::is_runtime_query;
pub(in crate::game) use query_kinds::reads_resolution;
use std::collections::BTreeSet;
use std::fmt;
pub(super) use token_creation::meld;

use vizier_content_magic::continuous_group::continuous_group;
use vizier_content_magic::{BasicLandType, GrantedKeyword, PermanentType, TokenDefId};
use vizier_core::PlayerId;
use vizier_rules::{
    ActionKind, Operation, Program, ProposalKind, QueryKind, Register, Ruleset, SelectorKind,
    ValueType, VerificationReport,
};

use crate::state::EvaluationState;
use crate::state::{ObjectLocation, ObjectReference, TargetRef};

#[path = "evaluator_action.rs"]
mod action;
#[cfg(test)]
#[path = "evaluator_activation_count_tests.rs"]
mod activation_count_tests;
#[path = "evaluator_attached_object_move.rs"]
mod attached_object_move;
#[cfg(test)]
#[path = "evaluator_attached_object_move_tests.rs"]
mod attached_object_move_tests;
#[path = "evaluator_attack_history.rs"]
mod attack_history;
#[cfg(test)]
#[path = "evaluator_attack_requirement_tests.rs"]
mod attack_requirement_tests;
#[path = "evaluator_bloodthirst.rs"]
mod bloodthirst;
#[path = "evaluator_celebration.rs"]
mod celebration;
#[cfg(test)]
#[path = "evaluator_combat_assignment_tests.rs"]
mod combat_assignment_tests;
#[cfg(test)]
#[path = "evaluator_combat_payment_tests.rs"]
mod combat_payment_tests;
#[path = "evaluator_constant.rs"]
mod constant;
#[path = "evaluator_infusion.rs"]
mod infusion;
#[path = "evaluator_mana_spent.rs"]
mod mana_spent;
#[path = "evaluator_revolt.rs"]
mod revolt;
#[path = "evaluator_room.rs"]
mod room;
pub(super) use constant::literal_value;

pub(super) fn constant_int(program: &Program, register: Register) -> Option<i64> {
    constant::int_value(program, register)
}

pub(super) fn constant_bool(program: &Program, register: Register) -> Option<bool> {
    constant::bool_value(program, register)
}
#[cfg(test)]
#[path = "evaluator_copy_tests.rs"]
mod copy_tests;
#[path = "evaluator_copy_tokens.rs"]
mod copy_tokens;
#[cfg(test)]
#[path = "evaluator_counter_payment_tests.rs"]
mod counter_payment_tests;
#[path = "evaluator_counter_query.rs"]
mod counter_query;
#[cfg(test)]
#[path = "evaluator_damage_death_replacement_tests.rs"]
mod damage_death_replacement_tests;
#[cfg(test)]
#[path = "evaluator_damage_result_tests.rs"]
mod damage_result_tests;
#[cfg(test)]
#[path = "evaluator_destruction_count_damage_tests.rs"]
mod destruction_count_damage_tests;
#[cfg(test)]
#[path = "evaluator_discard_action_tests.rs"]
mod discard_action_tests;
#[path = "evaluator_effect.rs"]
mod effect;
#[path = "evaluator_effect_group.rs"]
mod effect_group;
#[cfg(test)]
#[path = "evaluator_equalization_tests.rs"]
mod equalization_tests;
#[path = "evaluator_radiance.rs"]
mod evaluator_radiance;
#[cfg(test)]
#[path = "evaluator_forced_mana_transfer_tests.rs"]
mod forced_mana_transfer_tests;
#[path = "evaluator_integer.rs"]
mod integer;
#[cfg(test)]
#[path = "evaluator_life_paid_mana_tests.rs"]
mod life_paid_mana_tests;
#[cfg(test)]
#[path = "evaluator_marked_land_tests.rs"]
mod marked_land_tests;
#[cfg(test)]
#[path = "evaluator_megamorph_tests.rs"]
mod megamorph_tests;
#[path = "evaluator_native_registry.rs"]
mod native_registry;
#[path = "evaluator_object_numeric.rs"]
mod object_numeric;
#[path = "evaluator_operation.rs"]
mod operation;
#[cfg(test)]
#[path = "evaluator_optional_destruction_tests.rs"]
mod optional_destruction_tests;
#[cfg(test)]
#[path = "evaluator_ordered_resolution_action_tests.rs"]
mod ordered_resolution_action_tests;
#[cfg(test)]
#[path = "evaluator_owner_action_tests.rs"]
mod owner_action_tests;
#[path = "evaluator_payment.rs"]
mod payment;
#[cfg(test)]
#[path = "evaluator_phase_mana_tests.rs"]
mod phase_mana_tests;
#[path = "evaluator_predicate.rs"]
mod predicate;
#[path = "evaluator_relation_query.rs"]
mod relation_query;
pub(in crate::game) use predicate::{
    ChosenQuality, PredicateInput, chosen_color, chosen_quality, holds as predicate_holds,
    object_number,
};
pub(in crate::game) use runtime::PartnerTest;
#[cfg(test)]
#[path = "evaluator_prevention_tests.rs"]
mod prevention_tests;
#[cfg(test)]
#[path = "evaluator_procedure_operand_tests.rs"]
mod procedure_operand_tests;
#[cfg(test)]
#[path = "evaluator_proposal_tests.rs"]
mod proposal_tests;
#[cfg(test)]
#[path = "evaluator_public_decision_tests.rs"]
mod public_decision_tests;
#[path = "evaluator_query_life.rs"]
mod query_life;
#[cfg(test)]
#[path = "evaluator_random_outcome_tests.rs"]
mod random_outcome_tests;
#[path = "evaluator_runtime.rs"]
mod runtime;
#[cfg(test)]
#[path = "evaluator_sacrifice_objects_tests.rs"]
mod sacrifice_objects_tests;
#[cfg(test)]
#[path = "evaluator_schedule_tests.rs"]
mod schedule_tests;
#[path = "evaluator_selection.rs"]
mod selection;
#[cfg(test)]
#[path = "evaluator_selection_tests.rs"]
mod selection_tests;
#[path = "evaluator_sequence.rs"]
pub(super) mod sequence;
#[cfg(test)]
#[path = "evaluator_sequence_tests.rs"]
mod sequence_tests;
#[path = "evaluator_shared_values.rs"]
mod shared_values;
#[cfg(test)]
#[path = "evaluator_source_counter_life_tests.rs"]
mod source_counter_life_tests;
#[cfg(test)]
#[path = "evaluator_target_player_mana_tests.rs"]
mod target_player_mana_tests;
#[path = "evaluator_target_state.rs"]
mod target_state;
#[cfg(test)]
#[path = "evaluator_tests.rs"]
mod tests;
#[path = "evaluator_text_words.rs"]
mod text_words;
#[path = "evaluator_token_creation.rs"]
mod token_creation;
#[path = "evaluator_transform_query.rs"]
mod transform_query;
#[cfg(test)]
#[path = "evaluator_trigger_condition_tests.rs"]
mod trigger_condition_tests;
#[cfg(test)]
#[path = "evaluator_turn_damage_tests.rs"]
mod turn_damage_tests;
#[path = "evaluator_values.rs"]
mod values;
pub(in crate::game) use values::mana_kind;
#[path = "evaluator_work.rs"]
mod work;
pub(in crate::game) use work::operation_work;
#[cfg(test)]
#[path = "evaluator_work_tests.rs"]
mod work_tests;

pub(super) use effect::{
    ChosenSourceFilter, CoreActionEffect, DestroySelection, ExileViewer, HandDiscardFilter,
    ObjectSetZoneChange, ProgramCapture, ProgramCaptureValue, ProgramEffect, RelocationEffects,
    TokenAttack,
};
pub use runtime::RegionObjectKnowledge;
use runtime::RegisterFile;
pub(in crate::game) use runtime::{CastOriginRead, StackTargets};
pub(super) use runtime::{
    QualityValue, RuntimeLookup, RuntimeQueries, RuntimeRegionObjects, RuntimeValue,
};
use values::positive_mana_amount;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvaluationError {
    ProgramVerification,
    ParameterCount {
        expected: usize,
        actual: usize,
    },
    ParameterType {
        register: u16,
        expected: ValueType,
        actual: ValueType,
    },
    MissingRegister(u16),
    RegisterType {
        register: u16,
        expected: ValueType,
        actual: ValueType,
    },
    UnsupportedOperation(&'static str),
    UnsupportedProposal(ProposalKind),
    UnsupportedAction(ActionKind),
    UnregisteredNative(u32),
    UnsupportedNative(u32),
    NativeArguments(u32),
    InvalidManaKind(i64),
    InvalidManaAmount(i64),
    InvalidTextWordDomain(i64),
    InvalidDrawCount(i64),
    InvalidDiscardCount(i64),
    InvalidTokenCount(i64),
    InvalidActionCount(i64),
    SelectionBoundExceeded {
        actual: usize,
        maximum: u16,
    },
    UnsupportedCaptureValue(ValueType),
    InvalidPermanentTypeMask(i64),
    InvalidBasicLandTypeMask(i64),
    InvalidColorMask(i64),
    InvalidGrantedKeyword(i64),
    InvalidObjectReference,
    IntegerOverflow,
    DivisionByZero,
    MissingObjectController,
    MissingObjectOwner,
    MissingRegion,
    MissingSelectorQuery(SelectorKind),
    /// An object predicate atom could not be answered for a member.
    MissingPredicateQuery,
    MissingStateQuery(QueryKind),
    UnavailableSelectorQuery(SelectorKind),
    UnavailableStateQuery(QueryKind),
    MissingTargetDivision,
    InvalidTargetDivision {
        expected: i64,
        actual: i64,
    },
    ExplicitFailure(u16),
    WorkBudgetExhausted {
        required: u64,
        remaining: u64,
    },
}

impl fmt::Display for EvaluationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ProgramVerification => formatter.write_str("program verification failed"),
            Self::ParameterCount { expected, actual } => {
                write!(
                    formatter,
                    "program expected {expected} parameters, received {actual}"
                )
            }
            Self::ParameterType {
                register,
                expected,
                actual,
            }
            | Self::RegisterType {
                register,
                expected,
                actual,
            } => write!(
                formatter,
                "register {register} expected {expected:?}, received {actual:?}"
            ),
            Self::MissingRegister(register) => write!(formatter, "register {register} is unset"),
            Self::IntegerOverflow => write!(formatter, "integer operation overflowed"),
            Self::DivisionByZero => write!(formatter, "integer division by zero"),
            Self::UnsupportedOperation(operation) => {
                write!(formatter, "runtime does not support {operation}")
            }
            Self::UnsupportedProposal(kind) => write!(formatter, "unsupported proposal {kind:?}"),
            Self::UnsupportedAction(kind) => write!(formatter, "unsupported action {kind:?}"),
            Self::UnregisteredNative(id) => {
                write!(formatter, "native operation {id} is not registered")
            }
            Self::UnsupportedNative(id) => {
                write!(formatter, "native operation {id} has no runtime")
            }
            Self::NativeArguments(id) => write!(
                formatter,
                "native operation {id} received invalid arguments"
            ),
            Self::InvalidManaKind(kind) => write!(formatter, "invalid mana kind {kind}"),
            Self::InvalidManaAmount(amount) => write!(formatter, "invalid mana amount {amount}"),
            Self::InvalidTextWordDomain(domain) => {
                write!(formatter, "invalid text-word domain {domain}")
            }
            Self::InvalidDrawCount(count) => write!(formatter, "invalid draw count {count}"),
            Self::InvalidDiscardCount(count) => {
                write!(formatter, "invalid discard count {count}")
            }
            Self::InvalidTokenCount(count) => write!(formatter, "invalid token count {count}"),
            Self::InvalidActionCount(count) => write!(formatter, "invalid action count {count}"),
            Self::SelectionBoundExceeded { actual, maximum } => write!(
                formatter,
                "selection produced {actual} values above its {maximum} item bound"
            ),
            Self::UnsupportedCaptureValue(value_type) => {
                write!(
                    formatter,
                    "unsupported continuous-effect capture {value_type:?}"
                )
            }
            Self::InvalidPermanentTypeMask(mask) => {
                write!(formatter, "invalid permanent type mask {mask}")
            }
            Self::InvalidBasicLandTypeMask(mask) => {
                write!(formatter, "invalid basic land type mask {mask}")
            }
            Self::InvalidColorMask(mask) => write!(formatter, "invalid color mask {mask}"),
            Self::InvalidGrantedKeyword(keyword) => {
                write!(formatter, "invalid granted keyword {keyword}")
            }
            Self::InvalidObjectReference => {
                write!(
                    formatter,
                    "damage proposal requires a live object reference"
                )
            }
            Self::MissingObjectController => write!(formatter, "object has no controller"),
            Self::MissingObjectOwner => write!(formatter, "target has no object owner"),
            Self::MissingRegion => write!(formatter, "region is unavailable"),
            Self::MissingSelectorQuery(kind) => {
                write!(formatter, "selector query {kind:?} failed")
            }
            Self::MissingPredicateQuery => write!(formatter, "object predicate query failed"),
            Self::MissingStateQuery(kind) => write!(formatter, "state query {kind:?} failed"),
            Self::UnavailableSelectorQuery(kind) => {
                write!(formatter, "selector query {kind:?} needs unavailable state")
            }
            Self::UnavailableStateQuery(kind) => {
                write!(formatter, "state query {kind:?} needs unavailable state")
            }
            Self::MissingTargetDivision => write!(formatter, "target division is unavailable"),
            Self::InvalidTargetDivision { expected, actual } => write!(
                formatter,
                "target division totals {actual}, but damage requires {expected}"
            ),
            Self::ExplicitFailure(code) => write!(formatter, "program failed with code {code}"),
            Self::WorkBudgetExhausted {
                required,
                remaining,
            } => write!(
                formatter,
                "program requires {required} work units with {remaining} remaining"
            ),
        }
    }
}

impl std::error::Error for EvaluationError {}

#[cfg(test)]
pub(super) fn evaluate(
    queries: &dyn RuntimeQueries,
    ruleset: &Ruleset,
    program: &Program,
    parameters: Vec<RuntimeValue>,
) -> Result<Vec<ProgramEffect>, EvaluationError> {
    crate::state::profile::record_program_verified_during_evaluation();
    let verification = ruleset
        .verify(program)
        .map_err(|_| EvaluationError::ProgramVerification)?;
    evaluate_verified(queries, ruleset, program, verification, parameters)
}

pub(super) fn evaluate_verified(
    queries: &dyn RuntimeQueries,
    ruleset: &Ruleset,
    program: &Program,
    verification: VerificationReport,
    parameters: Vec<RuntimeValue>,
) -> Result<Vec<ProgramEffect>, EvaluationError> {
    evaluate_with_limits(
        queries,
        ruleset,
        program,
        parameters,
        verification.register_count,
        verification.worst_case_work,
    )
}

#[cfg(test)]
fn evaluate_with_work_budget(
    queries: &dyn RuntimeQueries,
    ruleset: &Ruleset,
    program: &Program,
    parameters: Vec<RuntimeValue>,
    work_budget: u64,
) -> Result<Vec<ProgramEffect>, EvaluationError> {
    let verified_register_count = ruleset
        .verify(program)
        .map_err(|_| EvaluationError::ProgramVerification)?
        .register_count;
    evaluate_with_limits(
        queries,
        ruleset,
        program,
        parameters,
        verified_register_count,
        work_budget,
    )
}

fn evaluate_with_limits(
    queries: &dyn RuntimeQueries,
    ruleset: &Ruleset,
    program: &Program,
    parameters: Vec<RuntimeValue>,
    verified_register_count: usize,
    work_budget: u64,
) -> Result<Vec<ProgramEffect>, EvaluationError> {
    let mut continuation =
        sequence::Continuation::new(program, parameters, verified_register_count, work_budget)?;
    let chunk = continuation.resume(queries, ruleset, program, sequence::Mode::Drain)?;
    if !chunk.complete || chunk.stop != sequence::Stop::Complete {
        return Err(EvaluationError::UnsupportedOperation("interactive program"));
    }
    Ok(if chunk.fizzled {
        Vec::new()
    } else {
        chunk.effects
    })
}
impl EvaluationState {
    fn charge(&mut self, required: u64) -> Result<(), EvaluationError> {
        if required > self.remaining_work {
            return Err(EvaluationError::WorkBudgetExhausted {
                required,
                remaining: self.remaining_work,
            });
        }
        self.remaining_work -= required;
        Ok(())
    }
}

fn evaluate_query(
    queries: &dyn RuntimeQueries,
    out: Register,
    kind: QueryKind,
    inputs: &[Register],
    registers: &mut RegisterFile,
    state: &mut EvaluationState,
) -> Result<(), EvaluationError> {
    // ForEach reuses the output register. Absence in an earlier iteration
    // must not suppress a later lookup of a different object (CR 608.2c).
    state.invalid_registers.remove(&out.index);
    if has_invalid_register(inputs, &state.invalid_registers) {
        state.invalid_registers.insert(out.index);
    } else if kind == QueryKind::ActivePlayer {
        match queries.active_player() {
            RuntimeLookup::Present(player) => {
                registers.insert(out.index, RuntimeValue::Player(player));
            }
            RuntimeLookup::Absent => {
                state.invalid_registers.insert(out.index);
            }
            RuntimeLookup::Unavailable => {
                return Err(EvaluationError::UnavailableStateQuery(kind));
            }
        }
    } else if kind == QueryKind::AnyPlayerLifeAtMost {
        let [threshold] = inputs else {
            return Err(EvaluationError::UnsupportedOperation("Query"));
        };
        query_life::any_player_at_most(queries, out, *threshold, registers)?;
    } else if kind == QueryKind::TargetObject {
        let [target] = inputs else {
            return Err(EvaluationError::UnsupportedOperation("Query"));
        };
        let TargetRef::Object(object) = target_value(registers, target.index)? else {
            return Err(EvaluationError::InvalidObjectReference);
        };
        registers.insert(
            out.index,
            RuntimeValue::Object(queries.target_object_reference(*object)),
        );
    } else if kind == QueryKind::ObjectAsTarget {
        let [object] = inputs else {
            return Err(EvaluationError::UnsupportedOperation("Query"));
        };
        let object = queries
            .object_incarnation(object_value(registers, object.index)?)
            .ok_or(EvaluationError::InvalidObjectReference)?;
        registers.insert(out.index, RuntimeValue::Target(TargetRef::Object(object)));
    } else if kind == QueryKind::GrantingObject {
        let [object] = inputs else {
            return Err(EvaluationError::UnsupportedOperation("Query"));
        };
        let origin = object_value(registers, object.index)?.clone();
        registers.insert(out.index, RuntimeValue::Object(origin));
    } else if kind == QueryKind::ImmediateSuccessorInRegion {
        let [object, region] = inputs else {
            return Err(EvaluationError::UnsupportedOperation("Query"));
        };
        match queries.immediate_successor_in_region(
            object_value(registers, object.index)?,
            region_value(registers, region.index)?,
        ) {
            RuntimeLookup::Present(current) => {
                registers.insert(out.index, RuntimeValue::Object(current));
            }
            RuntimeLookup::Absent => {
                state.invalid_registers.insert(out.index);
            }
            RuntimeLookup::Unavailable => return Err(EvaluationError::UnavailableStateQuery(kind)),
        }
    } else if matches!(
        kind,
        QueryKind::DefendingPlayer | QueryKind::AttachedPlayer | QueryKind::ChosenPlayer
    ) {
        let [object] = inputs else {
            return Err(EvaluationError::UnsupportedOperation("Query"));
        };
        match queries.object_player(kind, object_value(registers, object.index)?) {
            RuntimeLookup::Present(player) => {
                registers.insert(out.index, RuntimeValue::Player(player));
            }
            RuntimeLookup::Absent => {
                state.invalid_registers.insert(out.index);
            }
            RuntimeLookup::Unavailable => return Err(EvaluationError::UnavailableStateQuery(kind)),
        }
    } else if kind == QueryKind::AttackedRecipient {
        let [object] = inputs else {
            return Err(EvaluationError::UnsupportedOperation("Query"));
        };
        match queries.attacked_recipient(object_value(registers, object.index)?) {
            RuntimeLookup::Present(recipient) => {
                registers.insert(out.index, RuntimeValue::Target(recipient));
            }
            RuntimeLookup::Absent => {
                state.invalid_registers.insert(out.index);
            }
            RuntimeLookup::Unavailable => return Err(EvaluationError::UnavailableStateQuery(kind)),
        }
    } else if kind == QueryKind::AnnouncedShare {
        let [target, ability, group, total] = inputs else {
            return Err(EvaluationError::UnsupportedOperation("Query"));
        };
        let share = announced_share(queries, (*target, *ability, *group, *total), registers)?;
        registers.insert(out.index, RuntimeValue::Int(share));
    } else if kind == QueryKind::SoleObject {
        let [objects] = inputs else {
            return Err(EvaluationError::UnsupportedOperation("Query"));
        };
        if let [only] = object_set_value(registers, objects.index)? {
            let only = only.clone();
            registers.insert(out.index, RuntimeValue::Object(only));
        } else {
            state.invalid_registers.insert(out.index);
        }
    } else if matches!(
        kind,
        QueryKind::CurrentObject | QueryKind::ObjectInformation | QueryKind::ImmediateSuccessor
    ) {
        let [object] = inputs else {
            return Err(EvaluationError::UnsupportedOperation("Query"));
        };
        let reference = object_value(registers, object.index)?;
        let current = if kind == QueryKind::ImmediateSuccessor {
            queries.immediate_successor(reference)
        } else if kind == QueryKind::ObjectInformation {
            queries.object_information(reference)
        } else {
            queries.current_object(reference)
        };
        match current {
            RuntimeLookup::Present(current) => {
                registers.insert(out.index, RuntimeValue::Object(current));
            }
            RuntimeLookup::Absent => {
                state.invalid_registers.insert(out.index);
            }
            RuntimeLookup::Unavailable => {
                return Err(EvaluationError::UnavailableStateQuery(kind));
            }
        }
    } else if kind == QueryKind::SacrificeableObjects {
        let [objects] = inputs else {
            return Err(EvaluationError::UnsupportedOperation("Query"));
        };
        let objects = object_set_value(registers, objects.index)?;
        let RuntimeLookup::Present(able) = queries.sacrificeable(objects) else {
            return Err(EvaluationError::UnavailableStateQuery(kind));
        };
        registers.insert(out.index, RuntimeValue::ObjectSet(able));
    } else if kind == QueryKind::AttachedObject
        || kind == QueryKind::ChosenObject
        || kind == QueryKind::AttachedObjects
    {
        let [source] = inputs else {
            return Err(EvaluationError::UnsupportedOperation("Query"));
        };
        let source = object_value(registers, source.index)?;
        let related = if kind == QueryKind::ChosenObject {
            queries.chosen_object(source)
        } else {
            queries.attached_object(source)
        };
        match related {
            RuntimeLookup::Present(attached) if kind == QueryKind::AttachedObjects => {
                registers.insert(out.index, RuntimeValue::ObjectSet(vec![attached]));
            }
            RuntimeLookup::Absent if kind == QueryKind::AttachedObjects => {
                registers.insert(out.index, RuntimeValue::ObjectSet(Vec::new()));
            }
            RuntimeLookup::Present(attached) => {
                registers.insert(out.index, RuntimeValue::Object(attached));
            }
            RuntimeLookup::Absent => {
                state.invalid_registers.insert(out.index);
            }
            RuntimeLookup::Unavailable => {
                return Err(EvaluationError::UnavailableStateQuery(kind));
            }
        }
    } else {
        evaluate_runtime_query(queries, out, kind, inputs, registers)?;
    }
    Ok(())
}

fn evaluate_select(
    queries: &dyn RuntimeQueries,
    operation: &Operation,
    registers: &mut RegisterFile,
    state: &mut EvaluationState,
) -> Result<(), EvaluationError> {
    let Operation::Select {
        out,
        selector,
        inputs,
        maximum,
    } = operation
    else {
        unreachable!("selection dispatcher only accepts Select")
    };
    if has_invalid_register(inputs, &state.invalid_registers) {
        state.invalid_registers.insert(out.index);
    } else {
        let selected = selection::evaluate(queries, *selector, inputs, *maximum, registers)?;
        registers.insert(out.index, selected);
    }
    Ok(())
}

fn evaluate_select_matching(
    queries: &dyn RuntimeQueries,
    operation: &Operation,
    registers: &mut RegisterFile,
    state: &mut EvaluationState,
) -> Result<(), EvaluationError> {
    let Operation::SelectMatching {
        out,
        objects,
        predicate,
        inputs,
        maximum,
    } = operation
    else {
        unreachable!("predicate selection dispatcher only accepts SelectMatching")
    };
    if state.invalid_registers.contains(&objects.index)
        || has_invalid_register(inputs, &state.invalid_registers)
    {
        state.invalid_registers.insert(out.index);
    } else {
        let selected =
            predicate::select(queries, *objects, predicate, inputs, *maximum, registers)?;
        registers.insert(out.index, selected);
    }
    Ok(())
}

fn evaluate_resolve_region(
    queries: &dyn RuntimeQueries,
    operation: &Operation,
    registers: &mut RegisterFile,
    state: &mut EvaluationState,
) -> Result<(), EvaluationError> {
    let Operation::ResolveRegion { out, kind, owner } = operation else {
        unreachable!("region dispatcher only accepts ResolveRegion")
    };
    // As for a query: a skipped item of an earlier iteration must not
    // suppress the next one (rule 608.2c).
    state.invalid_registers.remove(&out.index);
    if owner
        .as_ref()
        .is_some_and(|owner| state.invalid_registers.contains(&owner.index))
    {
        state.invalid_registers.insert(out.index);
        return Ok(());
    }
    let owner = owner
        .as_ref()
        .map(|owner| player_value(registers, owner.index))
        .transpose()?;
    let region = queries
        .region(*kind, owner)
        .ok_or(EvaluationError::MissingRegion)?;
    registers.insert(out.index, RuntimeValue::Region(region));
    Ok(())
}

fn evaluate_capture(
    operation: &Operation,
    registers: &RegisterFile,
    state: &mut EvaluationState,
) -> Result<(), EvaluationError> {
    let Operation::Capture { capture_tag, value } = operation else {
        unreachable!("capture dispatcher only accepts capture operations")
    };
    // An event role only directs the binding of a parameter. A schedule or
    // a replacement that this program creates does not receive it.
    if vizier_content_magic::EventRole::is_capture_tag(*capture_tag) {
        return Ok(());
    }
    if vizier_rules::choice_prefix::gathered_capture(*capture_tag) {
        return gather(*capture_tag, *value, registers, state);
    }
    // A continuous creation reads the range of tags written last.
    let group = continuous_group(*capture_tag);
    state
        .captures
        .retain(|tag, _| continuous_group(*tag) <= group);
    state
        .invalid_captures
        .retain(|tag| continuous_group(*tag) <= group);
    if state.invalid_registers.contains(&value.index) {
        state.captures.remove(capture_tag);
        state.invalid_captures.insert(*capture_tag);
    } else {
        state.invalid_captures.remove(capture_tag);
        state.captures.insert(
            *capture_tag,
            require(registers, value.index, value.value_type)?.clone(),
        );
    }
    Ok(())
}

/// Add what one visit of a loop names to the set that the loop gathers. The
/// work is linear in the added items.
fn gather(
    capture_tag: u16,
    value: Register,
    registers: &RegisterFile,
    state: &mut EvaluationState,
) -> Result<(), EvaluationError> {
    if state.invalid_registers.contains(&value.index) {
        return Ok(());
    }
    let added = require(registers, value.index, value.value_type)?.clone();
    let held = state.captures.entry(capture_tag).or_insert_with(|| {
        if matches!(value.value_type, ValueType::Player | ValueType::PlayerSet) {
            RuntimeValue::PlayerSet(Vec::new())
        } else {
            RuntimeValue::ObjectSet(Vec::new())
        }
    });
    let expected = held.value_type();
    if let (RuntimeValue::PlayerSet(players), RuntimeValue::Player(player)) = (&mut *held, &added) {
        players.push(*player);
    } else if let (RuntimeValue::PlayerSet(players), RuntimeValue::PlayerSet(added)) =
        (&mut *held, &added)
    {
        if players.len() + added.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
            return Err(EvaluationError::UnsupportedOperation(
                "amounts of players past their bound",
            ));
        }
        players.extend_from_slice(added);
    } else if let (RuntimeValue::ObjectSet(objects), RuntimeValue::ObjectSet(added)) =
        (&mut *held, &added)
    {
        objects.extend_from_slice(added);
    } else if let (RuntimeValue::ObjectSet(objects), RuntimeValue::Object(added)) = (held, &added) {
        objects.push(added.clone());
    } else {
        return Err(EvaluationError::RegisterType {
            register: value.index,
            expected,
            actual: value.value_type,
        });
    }
    Ok(())
}

fn evaluate_result_proposal(
    out: Register,
    kind: ProposalKind,
    inputs: &[Register],
    registers: &mut RegisterFile,
    state: &mut EvaluationState,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    // An absent source cannot lose counters. Its untargeted trigger
    // still resolves (113.7a). The entry point has already checked the
    // legality of declared targets (608.2b).
    if kind == ProposalKind::CounterChange
        && let [recipient, _, _] = inputs
        && state.invalid_registers.contains(&recipient.index)
    {
        registers.insert(out.index, RuntimeValue::Int(0));
    } else if has_invalid_register(inputs, &state.invalid_registers) {
        state.invalid_registers.insert(out.index);
        // A skipped move moves nothing, so a later read of what arrived
        // finds no objects (rules 608.2b and 609.3).
        if kind == ProposalKind::ZoneMove
            && let Some(capture) = vizier_rules::zone_move_arrivals_capture(out)
        {
            state
                .captures
                .insert(capture.tag, RuntimeValue::ObjectSet(Vec::new()));
        }
    } else {
        evaluate_proposal_with_result(out, kind, inputs, registers, effects)?;
        if kind == ProposalKind::CounterChange {
            // No value exists before staging. The resolution cursor binds
            // the actual count before the next instruction may read it.
            return Ok(());
        }
        // A creation's set stays empty until the cursor commits it.
        let pending = if matches!(
            kind,
            ProposalKind::ZoneMove
                | ProposalKind::DestroyObjects
                | ProposalKind::CreateToken
                | ProposalKind::CreateTokenCopy
        ) {
            RuntimeValue::ObjectSet(Vec::new())
        } else {
            RuntimeValue::DamageResult(out.index)
        };
        registers.insert(out.index, pending);
    }
    Ok(())
}

fn evaluate_integer_operation(
    operation: &Operation,
    registers: &mut RegisterFile,
    state: &mut EvaluationState,
) -> Result<(), EvaluationError> {
    if let Operation::IntegerFunction {
        out,
        function,
        inputs,
    } = operation
    {
        return integer::function(*out, *function, inputs, registers, state);
    }
    if let Operation::CheckedNegate { out, input } = operation {
        if state.invalid_registers.contains(&input.index) {
            state.invalid_registers.insert(out.index);
            return Ok(());
        }
        let value = int_value(registers, input.index)?
            .checked_neg()
            .ok_or(EvaluationError::IntegerOverflow)?;
        registers.insert(out.index, RuntimeValue::Int(value));
        return Ok(());
    }
    let (out, left, right) = match operation {
        Operation::CheckedSubtractFloorZero { out, left, right }
        | Operation::CheckedAdd { out, left, right }
        | Operation::CheckedSubtract { out, left, right }
        | Operation::CheckedMultiply { out, left, right }
        | Operation::CompareInt {
            out, left, right, ..
        } => (*out, *left, *right),
        Operation::CheckedDivide {
            out,
            dividend,
            divisor,
            ..
        } => (*out, *dividend, *divisor),
        Operation::CheckedNegate { .. } => {
            unreachable!("checked negation returned before binary integer evaluation")
        }
        _ => unreachable!("integer evaluator received a non-integer operation"),
    };
    if state.invalid_registers.contains(&left.index)
        || state.invalid_registers.contains(&right.index)
    {
        state.invalid_registers.insert(out.index);
        return Ok(());
    }
    let left = int_value(registers, left.index)?;
    let right = int_value(registers, right.index)?;
    let value = match operation {
        Operation::CheckedSubtractFloorZero { .. } => RuntimeValue::Int(
            left.checked_sub(right)
                .ok_or(EvaluationError::IntegerOverflow)?
                .max(0),
        ),
        Operation::CheckedAdd { .. } => RuntimeValue::Int(
            left.checked_add(right)
                .ok_or(EvaluationError::IntegerOverflow)?,
        ),
        Operation::CheckedSubtract { .. } => RuntimeValue::Int(
            left.checked_sub(right)
                .ok_or(EvaluationError::IntegerOverflow)?,
        ),
        Operation::CompareInt { comparison, .. } => {
            RuntimeValue::Bool(comparison.holds(left, right))
        }
        Operation::CheckedDivide { rounding, .. } => {
            RuntimeValue::Int(integer::checked_divide(left, right, *rounding)?)
        }
        Operation::CheckedMultiply { .. } => RuntimeValue::Int(
            left.checked_mul(right)
                .ok_or(EvaluationError::IntegerOverflow)?,
        ),
        Operation::CheckedNegate { .. } => {
            unreachable!("checked negation returned before binary integer evaluation")
        }
        _ => unreachable!("integer evaluator received a non-integer operation"),
    };
    registers.insert(out.index, value);
    Ok(())
}

/// The cards of a set that would enter attached to a permanent (rule
/// 303.4i).
fn attachable_to_host(
    queries: &dyn RuntimeQueries,
    out: Register,
    [cards, hosts]: [Register; 2],
    registers: &mut RegisterFile,
) -> Result<(), EvaluationError> {
    let cards = object_set_value(registers, cards.index)?;
    let attachable = match object_set_value(registers, hosts.index)?.first() {
        Some(host) => {
            queries
                .attachable_cards(cards, host)
                .ok_or(EvaluationError::MissingStateQuery(
                    QueryKind::AttachableToHost,
                ))?
        }
        None => Vec::new(),
    };
    registers.insert(out.index, RuntimeValue::ObjectSet(attachable));
    Ok(())
}

fn object_cast_test(
    registers: &mut RegisterFile,
    queries: &dyn RuntimeQueries,
    (object, code): (vizier_rules::Register, vizier_rules::Register),
    out: vizier_rules::Register,
) -> Result<(), EvaluationError> {
    let test = u16::try_from(int_value(registers, code.index)?)
        .ok()
        .and_then(vizier_content_magic::CastTest::from_code)
        .ok_or(EvaluationError::UnsupportedOperation("cast test"))?;
    let holds = queries
        .object_cast_test(object_value(registers, object.index)?, test)
        .ok_or(EvaluationError::MissingStateQuery(
            QueryKind::ObjectCastTest,
        ))?;
    registers.insert(out.index, RuntimeValue::Bool(holds));
    Ok(())
}

fn evaluate_runtime_query(
    queries: &dyn RuntimeQueries,
    out: vizier_rules::Register,
    kind: QueryKind,
    inputs: &[vizier_rules::Register],
    registers: &mut RegisterFile,
) -> Result<(), EvaluationError> {
    match (kind, inputs) {
        (QueryKind::LibraryTopSharesSourceCreatureType, [source, player]) => {
            let result = queries
                .library_top_shares_source_creature_type(
                    object_value(registers, source.index)?,
                    player_value(registers, player.index)?,
                )
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Bool(result));
            Ok(())
        }
        (QueryKind::SpellManaSpent, [color]) => {
            mana_spent::evaluate(queries, out, *color, registers)
        }
        (QueryKind::PermanentCastingMana, [selector]) => {
            let amount = queries
                .permanent_casting_mana(int_value(registers, selector.index)?)
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Int(amount));
            Ok(())
        }
        (QueryKind::ObjectColorMask, [object]) => {
            let object = object_value(registers, object.index)?;
            let mut mask = 0;
            for color in vizier_content_magic::ManaColor::ALL {
                if queries
                    .object_has_color(object, color)
                    .ok_or(EvaluationError::MissingStateQuery(kind))?
                {
                    mask |= i64::from(color.runtime_bit());
                }
            }
            registers.insert(out.index, RuntimeValue::Int(mask));
            Ok(())
        }
        (QueryKind::ObjectCastingManaColors, [object]) => {
            let count = queries
                .object_casting_mana_colors(object_value(registers, object.index)?)
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Int(count));
            Ok(())
        }
        (QueryKind::PlayerCardsDrawnThisTurn, [player]) => {
            let count = queries
                .player_cards_drawn_this_turn(player_value(registers, player.index)?)
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Int(count));
            Ok(())
        }
        (QueryKind::SpellManaColorsSpent, []) => {
            let count = queries
                .spell_mana_colors_spent()
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Int(count));
            Ok(())
        }
        (QueryKind::SpellTimesKicked, []) => {
            let count = queries
                .spell_times_kicked()
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Int(count));
            Ok(())
        }
        (QueryKind::ConjureMark, []) => {
            let mark = queries
                .conjure_mark()
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Int(mark));
            Ok(())
        }
        (QueryKind::IntensityAdded, [card]) => {
            let added = queries
                .intensity_added(object_value(registers, card.index)?)
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Int(added));
            Ok(())
        }
        (QueryKind::ConjuredSince, [mark]) => {
            let cards = queries
                .conjured_since(int_value(registers, mark.index)?)
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::ObjectSet(cards));
            Ok(())
        }
        (QueryKind::AbilityResolutionsThisTurn, []) => {
            let count = queries
                .ability_resolutions_this_turn()
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Int(count));
            Ok(())
        }
        (QueryKind::GiftWasPromised, []) => {
            let value = queries
                .gift_was_promised()
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Bool(value));
            Ok(())
        }
        (QueryKind::OwnedCommandersOnBattlefieldOrCommand, [player]) => {
            let candidates = queries
                .owned_commanders_on_battlefield_or_command(player_value(registers, player.index)?)
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::ObjectSet(candidates));
            Ok(())
        }
        (QueryKind::MeldCandidates, [source, controller, ability, attacking]) => {
            let objects = queries
                .meld_candidates(
                    object_value(registers, source.index)?,
                    player_value(registers, controller.index)?,
                    ability_value(registers, ability.index)?,
                    bool_value(registers, attacking.index)?,
                )
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::ObjectSet(objects));
            Ok(())
        }
        (QueryKind::GiftRecipient, []) => {
            let value = queries
                .gift_recipient()
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Player(value));
            Ok(())
        }
        (QueryKind::ModeChooser, []) => {
            let value = queries
                .mode_chooser()
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Player(value));
            Ok(())
        }
        (QueryKind::SpellUsedTeamwork, []) => {
            let paid = queries
                .spell_used_teamwork()
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Bool(paid));
            Ok(())
        }
        (QueryKind::SpellCastDuringOwnMainPhase, []) => {
            let value = queries
                .spell_cast_during_own_main_phase()
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Bool(value));
            Ok(())
        }
        (QueryKind::SpellWasKicked, []) => {
            let times_kicked = queries
                .spell_was_kicked()
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Bool(times_kicked));
            Ok(())
        }
        (QueryKind::SpellCastTest, [code]) => {
            let test = u16::try_from(int_value(registers, code.index)?)
                .ok()
                .and_then(vizier_content_magic::CastTest::from_code)
                .ok_or(EvaluationError::UnsupportedOperation("cast test"))?;
            let holds = queries
                .spell_cast_test(test)
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Bool(holds));
            Ok(())
        }
        (QueryKind::ObjectCastTest, [object, code]) => {
            object_cast_test(registers, queries, (*object, *code), out)
        }
        (QueryKind::SpellProwlPaid, []) => {
            let times_kicked = queries
                .spell_prowl_paid()
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Bool(times_kicked));
            Ok(())
        }
        (QueryKind::ObjectInRegion, [object, region]) => {
            let object = object_value(registers, object.index)?;
            let region = region_value(registers, region.index)?;
            let present = queries
                .object_in_region(object, region)
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Bool(present));
            Ok(())
        }
        (QueryKind::ObjectInSet, [object, set]) => {
            let object = object_value(registers, object.index)?;
            let set = object_set_value(registers, set.index)?;
            registers.insert(out.index, RuntimeValue::Bool(set.contains(object)));
            Ok(())
        }
        (QueryKind::TargetSetSize, [targets]) => {
            let count = i64::try_from(target_set_value(registers, targets.index)?.len())
                .map_err(|_| EvaluationError::IntegerOverflow)?;
            registers.insert(out.index, RuntimeValue::Int(count));
            Ok(())
        }
        (QueryKind::ObjectSetSize, [objects]) => {
            let values = object_set_value(registers, objects.index)?;
            let count =
                i64::try_from(values.len()).map_err(|_| EvaluationError::IntegerOverflow)?;
            registers.insert(out.index, RuntimeValue::Int(count));
            Ok(())
        }
        (QueryKind::StackCopiesOfCards, [cards]) => {
            let count = queries
                .stack_copies_of(object_set_value(registers, cards.index)?)
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            let count = i64::try_from(count).map_err(|_| EvaluationError::IntegerOverflow)?;
            registers.insert(out.index, RuntimeValue::Int(count));
            Ok(())
        }
        (QueryKind::AttachableToHost, [cards, hosts]) => {
            attachable_to_host(queries, out, [*cards, *hosts], registers)
        }
        (QueryKind::SpellObjectTarget, [spell]) => {
            let mut targets = queries
                .spell_object_targets(object_value(registers, spell.index)?)
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            if targets.len() != 1 {
                targets.clear();
            }
            registers.insert(out.index, RuntimeValue::ObjectSet(targets));
            Ok(())
        }
        (QueryKind::CounterKindTag, [kind]) => {
            let RuntimeValue::CounterKind(id) = require(registers, kind.index, kind.value_type)?
            else {
                return Err(EvaluationError::UnsupportedOperation(
                    "tag of another value",
                ));
            };
            let tag = vizier_rules::CounterKind::ALL
                .iter()
                .copied()
                .find(|counter| crate::game::counter_kind::kind_id(*counter) == *id)
                .ok_or(EvaluationError::UnsupportedOperation(
                    "counter kind without a tag",
                ))?
                .runtime_tag();
            registers.insert(out.index, RuntimeValue::Int(tag));
            Ok(())
        }
        (QueryKind::PlayerSetSize, [players]) => {
            let values = player_set_value(registers, players.index)?;
            let count =
                i64::try_from(values.len()).map_err(|_| EvaluationError::IntegerOverflow)?;
            registers.insert(out.index, RuntimeValue::Int(count));
            Ok(())
        }
        (QueryKind::PlayerCopies, [player, count]) => {
            let player = player_value(registers, player.index)?;
            let count = usize::try_from(int_value(registers, count.index)?)
                .ok()
                .filter(|count| *count <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
                .ok_or(EvaluationError::UnsupportedOperation(
                    "amounts of players past their bound",
                ))?;
            registers.insert(out.index, RuntimeValue::PlayerSet(vec![player; count]));
            Ok(())
        }
        (QueryKind::PlayerCount, [player, players]) => {
            let player = player_value(registers, player.index)?;
            let found = player_set_value(registers, players.index)?
                .iter()
                .filter(|named| **named == player)
                .count();
            let found = i64::try_from(found).map_err(|_| EvaluationError::IntegerOverflow)?;
            registers.insert(out.index, RuntimeValue::Int(found));
            Ok(())
        }
        (QueryKind::PlayerInSet, [player, players]) => {
            let player = player_value(registers, player.index)?;
            let found = player_set_value(registers, players.index)?.contains(&player);
            registers.insert(out.index, RuntimeValue::Bool(found));
            Ok(())
        }
        (QueryKind::Controller, [object]) => {
            let object = object_value(registers, object.index)?;
            let controller = queries
                .object_controller(object)
                .ok_or(EvaluationError::MissingObjectController)?;
            registers.insert(out.index, RuntimeValue::Player(controller));
            Ok(())
        }
        (QueryKind::Owner, [target]) => {
            let target = target_value(registers, target.index)?;
            let owner = queries
                .target_owner(target)
                .ok_or(EvaluationError::MissingObjectOwner)?;
            registers.insert(out.index, RuntimeValue::Player(owner));
            Ok(())
        }
        (QueryKind::ObjectOwner, [object]) => {
            let object = object_value(registers, object.index)?;
            let owner = queries
                .object_owner(object)
                .ok_or(EvaluationError::MissingObjectOwner)?;
            registers.insert(out.index, RuntimeValue::Player(owner));
            Ok(())
        }
        (QueryKind::OpponentOfPlayer, [player]) => {
            let opponent = queries
                .opponent_of(player_value(registers, player.index)?)
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Player(opponent));
            Ok(())
        }
        (QueryKind::PlayerSeatedAfter, [player, seats]) => {
            let player = player_value(registers, player.index)?;
            let seats = int_value(registers, seats.index)?;
            // The turn order from the active player keeps the seats in order
            // and holds only the players in the game.
            let players = queries.players_in_turn_order();
            let seat = players
                .iter()
                .position(|candidate| *candidate == player)
                .zip(i64::try_from(players.len()).ok())
                .and_then(|(seat, count)| {
                    let seat = i64::try_from(seat).ok()?.checked_add(seats)?;
                    usize::try_from(seat.rem_euclid(count)).ok()
                })
                .and_then(|seat| players.get(seat).copied())
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Player(seat));
            Ok(())
        }
        (QueryKind::OpponentsAtLeast, [player, minimum]) => {
            let minimum = u16::try_from(int_value(registers, minimum.index)?)
                .map_err(|_| EvaluationError::UnsupportedOperation("opponent threshold"))?;
            let matches = queries
                .opponents_at_least(player_value(registers, player.index)?, minimum)
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Bool(matches));
            Ok(())
        }
        (QueryKind::SamePlayer, [left, right]) => {
            let same =
                player_value(registers, left.index)? == player_value(registers, right.index)?;
            registers.insert(out.index, RuntimeValue::Bool(same));
            Ok(())
        }
        (QueryKind::PlayersAreOpponents, [left, right]) => {
            let opponents = queries
                .players_are_opponents(
                    player_value(registers, left.index)?,
                    player_value(registers, right.index)?,
                )
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Bool(opponents));
            Ok(())
        }
        _ => evaluate_state_query(queries, out, kind, inputs, registers),
    }
}

fn evaluate_state_query(
    queries: &dyn RuntimeQueries,
    out: vizier_rules::Register,
    kind: QueryKind,
    inputs: &[vizier_rules::Register],
    registers: &mut RegisterFile,
) -> Result<(), EvaluationError> {
    if counter_query::evaluate(queries, out, kind, inputs, registers)?
        || player_extremes::evaluate(queries, out, kind, inputs, registers)?
        || attack_history::evaluate(queries, out, kind, inputs, registers)?
        || relation_query::evaluate(queries, out, kind, inputs, registers)?
        || bloodthirst::evaluate(queries, out, kind, inputs, registers)?
        || infusion::evaluate(queries, out, kind, inputs, registers)?
        || revolt::evaluate(queries, out, kind, inputs, registers)?
        || celebration::evaluate(queries, out, kind, inputs, registers)?
        || transform_query::evaluate(queries, out, kind, inputs, registers)?
        || object_numeric::evaluate(queries, out, kind, inputs, registers)?
    {
        return Ok(());
    }
    if let (QueryKind::TurnWindow, [player, window]) = (kind, inputs) {
        let tag = int_value(registers, window.index)?;
        let open = u8::try_from(tag)
            .ok()
            .and_then(vizier_rules::TurnWindow::from_tag)
            .and_then(|window| {
                let player = player_value(registers, player.index).ok()?;
                queries.turn_window_is_open(player, window)
            })
            .ok_or(EvaluationError::MissingStateQuery(kind))?;
        registers.insert(out.index, RuntimeValue::Bool(open));
        return Ok(());
    }
    if let (QueryKind::ObjectExcessDamageThisTurn, [object]) = (kind, inputs) {
        let excess = queries
            .object_excess_damage_this_turn(object_value(registers, object.index)?)
            .ok_or(EvaluationError::MissingStateQuery(kind))?;
        registers.insert(out.index, RuntimeValue::Int(excess));
        return Ok(());
    }
    if let (QueryKind::ObjectDealtDamageToOpponentThisTurn, [object, player]) = (kind, inputs) {
        let dealt = queries
            .object_dealt_damage_to_opponent_this_turn(
                object_value(registers, object.index)?,
                player_value(registers, player.index)?,
            )
            .ok_or(EvaluationError::MissingStateQuery(kind))?;
        registers.insert(out.index, RuntimeValue::Bool(dealt));
        return Ok(());
    }
    if let (QueryKind::ProtectedByOpponent, [object, player]) = (kind, inputs) {
        let battle = object_value(registers, object.index)?;
        let opposed = match queries.object_player(kind, battle) {
            RuntimeLookup::Present(protector) => queries
                .players_are_opponents(player_value(registers, player.index)?, protector)
                .ok_or(EvaluationError::MissingStateQuery(kind))?,
            RuntimeLookup::Absent => false,
            RuntimeLookup::Unavailable => {
                return Err(EvaluationError::UnavailableStateQuery(kind));
            }
        };
        registers.insert(out.index, RuntimeValue::Bool(opposed));
        return Ok(());
    }
    if let (QueryKind::ControlExchangePossible, [objects]) = (kind, inputs) {
        let possible = queries
            .control_exchange_possible(object_set_value(registers, objects.index)?)
            .ok_or(EvaluationError::MissingStateQuery(kind))?;
        registers.insert(out.index, RuntimeValue::Bool(possible));
        return Ok(());
    }
    if let (QueryKind::TargetHasKeyword, [target, keyword]) = (kind, inputs) {
        let keyword = granted_keyword(int_value(registers, keyword.index)?)?;
        let has_keyword = queries
            .target_has_keyword(target_value(registers, target.index)?, keyword)
            .ok_or(EvaluationError::MissingStateQuery(kind))?;
        registers.insert(out.index, RuntimeValue::Bool(has_keyword));
        return Ok(());
    }
    if let (QueryKind::TargetHasColors, [target, colors]) = (kind, inputs) {
        let mask = int_value(registers, colors.index)?;
        let colors = mana_colors(mask)?;
        let matched = queries
            .target_has_colors(target_value(registers, target.index)?, &colors)
            .ok_or(EvaluationError::MissingStateQuery(kind))?;
        registers.insert(out.index, RuntimeValue::Bool(matched));
        return Ok(());
    }
    if let (QueryKind::ObjectBlockedOrWasBlockedSinceLastUpkeep, [object, player]) = (kind, inputs)
    {
        return query_kinds::evaluate_block_history(queries, out, *object, *player, registers);
    }
    if query_boolean::evaluate(queries, out, kind, inputs, registers)? {
        return Ok(());
    }
    if let (QueryKind::ObjectAcquiredByThisTurn, [object, player]) = (kind, inputs) {
        let acquired = queries
            .object_acquired_by_this_turn(
                object_value(registers, object.index)?,
                player_value(registers, player.index)?,
            )
            .ok_or(EvaluationError::MissingStateQuery(kind))?;
        registers.insert(out.index, RuntimeValue::Bool(acquired));
        return Ok(());
    }
    if let (QueryKind::ObjectContinuouslyControlledBySinceTurnStart, [object, player]) =
        (kind, inputs)
    {
        let controlled = queries
            .object_continuously_controlled_by_since_turn_start(
                object_value(registers, object.index)?,
                player_value(registers, player.index)?,
            )
            .ok_or(EvaluationError::MissingStateQuery(kind))?;
        registers.insert(out.index, RuntimeValue::Bool(controlled));
        return Ok(());
    }
    if let Some(matches) = target_matches_characteristics(queries, kind, inputs, registers)? {
        registers.insert(out.index, RuntimeValue::Bool(matches));
        return Ok(());
    }
    let value = match (kind, inputs) {
        (QueryKind::VoidCondition, []) => {
            return query_kinds::evaluate_void(queries, out, registers);
        }
        (QueryKind::ObjectChosenColor, [object]) => queries
            .object_chosen_color(object_value(registers, object.index)?)
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::ObjectChosenBasicLandType, [object]) => queries
            .object_chosen_basic_land_type(object_value(registers, object.index)?)
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::ObjectCharacteristicCount, [object, selector]) => queries
            .object_characteristic_count(
                object_value(registers, object.index)?,
                int_value(registers, selector.index)?,
            )
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::ObjectOtherControlledSubtypeCount, [object, subtype]) => queries
            .object_other_controlled_subtype_count(
                object_value(registers, object.index)?,
                subtype_value(registers, subtype.index)?,
            )
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::ObjectOtherBattlefieldSubtypeCount, [object, subtype]) => queries
            .object_other_battlefield_subtype_count(
                object_value(registers, object.index)?,
                subtype_value(registers, subtype.index)?,
            )
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::ObjectStoredInteger, [object, slot, default]) => queries
            .object_stored_integer(
                object_value(registers, object.index)?,
                int_value(registers, slot.index)?,
                int_value(registers, default.index)?,
            )
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::ObjectTimesMutated, [object]) => queries
            .object_times_mutated(object_value(registers, object.index)?)
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::ObjectEntryLifePaid, [object]) => queries
            .object_stored_integer(object_value(registers, object.index)?, 0, 0)
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::AbilityActivationsThisTurn, [object, ability]) => queries
            .ability_activations_this_turn(
                object_value(registers, object.index)?,
                ability_value(registers, ability.index)?,
            )
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::PlayerHandSize, [player]) => queries
            .player_hand_size(player_value(registers, player.index)?)
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::CounterableCount, [objects]) => {
            let mut count: i64 = 0;
            for object in object_set_value(registers, objects.index)? {
                if queries
                    .object_counterable(object)
                    .ok_or(EvaluationError::MissingStateQuery(kind))?
                {
                    count += 1;
                }
            }
            count
        }
        (QueryKind::RegionObjectCount, [region]) => queries
            .region_object_count(region_value(registers, region.index)?)
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::PlayerSpeed, [player]) => queries
            .player_speed(player_value(registers, player.index)?)
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::OpponentCount, [player]) => queries
            .opponent_count(player_value(registers, player.index)?)
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::PlayerLifeTotal, [player]) => queries
            .player_life_total(player_value(registers, player.index)?)
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::PlayerStartingLife, [player]) => queries
            .player_starting_life(player_value(registers, player.index)?)
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::ControlledBasicLandTypeCount, [player]) => queries
            .controlled_basic_land_type_count(player_value(registers, player.index)?)
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::ControlledBasicLandCount, [player, land_type]) => {
            let mask = int_value(registers, land_type.index)?;
            let land_types = basic_land_types(mask)?;
            let [land_type] = land_types.as_slice() else {
                return Err(EvaluationError::InvalidBasicLandTypeMask(mask));
            };
            queries
                .controlled_basic_land_count(player_value(registers, player.index)?, *land_type)
                .ok_or(EvaluationError::MissingStateQuery(kind))?
        }
        (QueryKind::ControlledSnowLandCount, [player]) => queries
            .controlled_snow_land_count(player_value(registers, player.index)?)
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::PlayerDamageThisTurn, [player]) => queries
            .player_damage_this_turn(player_value(registers, player.index)?)
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::PlayerLifeGainedThisTurn, [player]) => queries
            .player_life_gained_this_turn(player_value(registers, player.index)?)
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::PlayerDamageByPermanentTypeThisTurn, [player, permanent_type]) => {
            let mask = int_value(registers, permanent_type.index)?;
            let permanent_types = permanent_types(mask)?;
            let [permanent_type] = permanent_types.as_slice() else {
                return Err(EvaluationError::InvalidPermanentTypeMask(mask));
            };
            queries
                .player_damage_by_permanent_type_this_turn(
                    player_value(registers, player.index)?,
                    *permanent_type,
                )
                .ok_or(EvaluationError::MissingStateQuery(kind))?
        }
        (QueryKind::CreaturesDiedThisTurn, []) => queries
            .creatures_died_this_turn()
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::ObjectHasCardName, [object, name]) => {
            let RuntimeValue::CardName(name) = require(registers, name.index, ValueType::CardName)?
            else {
                return Err(EvaluationError::MissingStateQuery(kind));
            };
            let matches = queries
                .object_has_card_name(object_value(registers, object.index)?, *name)
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Bool(matches));
            return Ok(());
        }
        (QueryKind::TargetController, [target]) => {
            let controller = queries
                .target_controller(target_value(registers, target.index)?)
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            registers.insert(out.index, RuntimeValue::Player(controller));
            return Ok(());
        }
        (QueryKind::TargetPower, [target]) => queries
            .target_power(target_value(registers, target.index)?)
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::TargetToughness, [target]) => queries
            .target_toughness(target_value(registers, target.index)?)
            .ok_or(EvaluationError::MissingStateQuery(kind))?,
        (QueryKind::TargetManaValue, [target]) => {
            let TargetRef::Object(object) = target_value(registers, target.index)? else {
                return Err(EvaluationError::MissingStateQuery(kind));
            };
            queries
                .object_mana_value(&ObjectReference::Live(*object))
                .ok_or(EvaluationError::MissingStateQuery(kind))?
        }
        (
            QueryKind::ObjectsAboveSourceByCardTypeCount
            | QueryKind::ObjectDirectlyAboveSourceByCardTypeCount,
            [source, card_types],
        ) => {
            let mask = int_value(registers, card_types.index)?;
            let permanent_types = permanent_types(mask)?;
            queries
                .objects_above_source_by_card_type_count(
                    target_value(registers, source.index)?,
                    &permanent_types,
                    kind == QueryKind::ObjectDirectlyAboveSourceByCardTypeCount,
                )
                .ok_or(EvaluationError::MissingStateQuery(kind))?
        }
        _ => return Err(EvaluationError::UnsupportedOperation("Query")),
    };
    registers.insert(out.index, RuntimeValue::Int(value));
    Ok(())
}

fn target_matches_characteristics(
    queries: &dyn RuntimeQueries,
    kind: QueryKind,
    inputs: &[vizier_rules::Register],
    registers: &RegisterFile,
) -> Result<Option<bool>, EvaluationError> {
    let (QueryKind::TargetMatchesCharacteristics, [target, types, colors]) = (kind, inputs) else {
        return Ok(None);
    };
    let types = permanent_types(int_value(registers, types.index)?)?;
    let mask = int_value(registers, colors.index)?;
    if !(0..=31).contains(&mask) {
        return Err(EvaluationError::InvalidActionCount(mask));
    }
    let colors = vizier_content_magic::ManaColor::ALL
        .into_iter()
        .filter(|color| mask & i64::from(color.runtime_bit()) != 0)
        .collect::<Vec<_>>();
    queries
        .target_matches_characteristics(target_value(registers, target.index)?, &types, &colors)
        .ok_or(EvaluationError::MissingStateQuery(kind))
        .map(Some)
}

fn has_invalid_register(inputs: &[vizier_rules::Register], invalid: &BTreeSet<u16>) -> bool {
    inputs
        .iter()
        .any(|register| invalid.contains(&register.index))
}

fn evaluate_zone_move(
    inputs: &[Register],
    registers: &RegisterFile,
) -> Result<EvaluatedZoneMove, EvaluationError> {
    let (target, destination, controller, enters_tapped) = match inputs {
        [target, destination, controller] => (*target, *destination, *controller, false),
        [target, destination, controller, tapped] => (
            *target,
            *destination,
            *controller,
            bool_value(registers, tapped.index)?,
        ),
        _ => return Err(EvaluationError::UnsupportedProposal(ProposalKind::ZoneMove)),
    };
    Ok(EvaluatedZoneMove {
        target: target_value(registers, target.index)?.clone(),
        destination: region_value(registers, destination.index)?,
        controller: player_value(registers, controller.index)?,
        enters_tapped,
    })
}

/// The share that was announced for one target, after a check of the total.
fn announced_share(
    queries: &dyn RuntimeQueries,
    (target, ability, group, total): (
        vizier_rules::Register,
        vizier_rules::Register,
        vizier_rules::Register,
        vizier_rules::Register,
    ),
    registers: &RegisterFile,
) -> Result<i64, EvaluationError> {
    let ability = ability_value(registers, ability.index)?;
    let group = int_value(registers, group.index)?;
    let expected = int_value(registers, total.index)?;
    let total = queries
        .selected_target_division_total(ability, group)
        .ok_or(EvaluationError::MissingTargetDivision)?;
    if !vizier_content_magic::counted_division(expected) && total != expected {
        return Err(EvaluationError::InvalidTargetDivision {
            expected,
            actual: total,
        });
    }
    let target = target_value(registers, target.index)?;
    queries
        .selected_target_division(target, group)
        .ok_or(EvaluationError::MissingTargetDivision)
}

fn evaluate_proposal(
    queries: &dyn RuntimeQueries,
    kind: ProposalKind,
    inputs: &[vizier_rules::Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    match (kind, inputs) {
        (ProposalKind::Damage, [target, ability, group, amount])
            if target.value_type == ValueType::Target
                && ability.value_type == ValueType::Ability
                && group.value_type == ValueType::Int
                && amount.value_type == ValueType::Int =>
        {
            let amount = announced_share(queries, (*target, *ability, *group, *amount), registers)?;
            let target = target_value(registers, target.index)?.clone();
            effects.push(ProgramEffect::Damage { target, amount });
            Ok(())
        }
        (ProposalKind::Damage, [target, amount]) if target.value_type == ValueType::Target => {
            let target_value = target_value(registers, target.index)?.clone();
            let amount_value = int_value(registers, amount.index)?;
            effects.push(ProgramEffect::Damage {
                target: target_value,
                amount: amount_value,
            });
            Ok(())
        }
        (ProposalKind::Damage, [player, amount]) if player.value_type == ValueType::Player => {
            let player_value = player_value(registers, player.index)?;
            let amount_value = int_value(registers, amount.index)?;
            effects.push(ProgramEffect::Damage {
                target: TargetRef::Player(player_value),
                amount: amount_value,
            });
            Ok(())
        }
        (ProposalKind::Damage, [object, amount]) if object.value_type == ValueType::Object => {
            let ObjectReference::Live(object) = object_value(registers, object.index)? else {
                return Err(EvaluationError::InvalidObjectReference);
            };
            effects.push(ProgramEffect::Damage {
                target: TargetRef::Object(*object),
                amount: int_value(registers, amount.index)?,
            });
            Ok(())
        }
        (ProposalKind::LifeChange, [player, amount]) => {
            effects.push(ProgramEffect::LifeChange {
                player: player_value(registers, player.index)?,
                amount: int_value(registers, amount.index)?,
            });
            Ok(())
        }
        (ProposalKind::Draw, [player, count]) => {
            let count = int_value(registers, count.index)?;
            if count < 0 {
                return Err(EvaluationError::InvalidDrawCount(count));
            }
            let player = player_value(registers, player.index)?;
            if count > 0 {
                effects.push(ProgramEffect::Proposal(EvaluatedProposal::Draw {
                    player,
                    count,
                }));
            }
            Ok(())
        }
        (ProposalKind::ZoneMove, _) => {
            effects.push(ProgramEffect::Proposal(EvaluatedProposal::ZoneMove(
                evaluate_zone_move(inputs, registers)?,
            )));
            Ok(())
        }
        (ProposalKind::CounterChange, [target, counter_kind, amount]) => {
            effects.push(ProgramEffect::CounterChange {
                target: target_value(registers, target.index)?.clone(),
                counter_kind: int_value(registers, counter_kind.index)?,
                amount: int_value(registers, amount.index)?,
            });
            Ok(())
        }
        (ProposalKind::CreateToken | ProposalKind::CreateTokenCopy, _) => {
            evaluate_creation(kind, inputs, registers, effects)
        }
        (ProposalKind::Discard, [object]) => {
            effects.push(ProgramEffect::CoreAction(CoreActionEffect::DiscardObject {
                object: object_value(registers, object.index)?.clone(),
            }));
            Ok(())
        }
        (ProposalKind::Reveal, [objects, players]) => {
            effects.push(ProgramEffect::RevealObjects {
                objects: object_set_value(registers, objects.index)?.to_vec(),
                viewers: player_set_value(registers, players.index)?.to_vec(),
            });
            Ok(())
        }
        (ProposalKind::RecordChosenValue, [target, value]) => {
            let value = match require(registers, value.index, value.value_type)? {
                RuntimeValue::Color(value) => crate::state::DecisionValue::Color(*value),
                RuntimeValue::CardName(value) => crate::state::DecisionValue::CardName(*value),
                RuntimeValue::BasicLandType(value) => {
                    crate::state::DecisionValue::BasicLandType(*value)
                }
                _ => return Err(EvaluationError::UnsupportedProposal(kind)),
            };
            effects.push(ProgramEffect::RecordChosenValue {
                target: target_value(registers, target.index)?.clone(),
                value,
            });
            Ok(())
        }
        (ProposalKind::TapState, [target, tapped]) => {
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::SetObjectTapped {
                    target: target_value(registers, target.index)?.clone(),
                    tapped: bool_value(registers, tapped.index)?,
                },
            ));
            Ok(())
        }
        (kind, _) => Err(EvaluationError::UnsupportedProposal(kind)),
    }
}

fn evaluate_proposal_with_result(
    out: vizier_rules::Register,
    kind: ProposalKind,
    inputs: &[vizier_rules::Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    if matches!(
        kind,
        ProposalKind::CreateToken | ProposalKind::CreateTokenCopy
    ) {
        return evaluate_creation(kind, inputs, registers, effects);
    }
    let effect = match (kind, inputs) {
        (ProposalKind::ZoneMove, [objects, destination, controller, owner, tapped]) => {
            ProgramEffect::MoveObjectsWithResult {
                objects: bounded_result_objects(registers, *objects)?.to_vec(),
                destination: region_value(registers, destination.index)?,
                controller: (!bool_value(registers, owner.index)?)
                    .then(|| player_value(registers, controller.index))
                    .transpose()?,
                enters_tapped: bool_value(registers, tapped.index)?,
                entry_counters: None,
                face_down: None,
            }
        }
        (ProposalKind::ZoneMove, [objects, destination, controller, owner, tapped, viewer]) => {
            ProgramEffect::MoveObjectsWithResult {
                objects: bounded_result_objects(registers, *objects)?.to_vec(),
                destination: region_value(registers, destination.index)?,
                controller: (!bool_value(registers, owner.index)?)
                    .then(|| player_value(registers, controller.index))
                    .transpose()?,
                enters_tapped: bool_value(registers, tapped.index)?,
                entry_counters: None,
                face_down: Some(if viewer.value_type == vizier_rules::ValueType::Player {
                    ExileViewer::Player(player_value(registers, viewer.index)?)
                } else if bool_value(registers, viewer.index)? {
                    ExileViewer::Looker(player_value(registers, controller.index)?)
                } else {
                    ExileViewer::Nobody
                }),
            }
        }
        (
            ProposalKind::ZoneMove,
            [
                objects,
                destination,
                controller,
                owner,
                tapped,
                counter,
                amount,
            ],
        ) => ProgramEffect::MoveObjectsWithResult {
            objects: bounded_result_objects(registers, *objects)?.to_vec(),
            destination: region_value(registers, destination.index)?,
            controller: (!bool_value(registers, owner.index)?)
                .then(|| player_value(registers, controller.index))
                .transpose()?,
            enters_tapped: bool_value(registers, tapped.index)?,
            entry_counters: Some((
                int_value(registers, counter.index)?,
                int_value(registers, amount.index)?,
            )),
            face_down: None,
        },
        (ProposalKind::CounterChange, [target, counter_kind, amount]) => {
            ProgramEffect::CounterChange {
                target: target_value(registers, target.index)?.clone(),
                counter_kind: int_value(registers, counter_kind.index)?,
                amount: int_value(registers, amount.index)?,
            }
        }
        (ProposalKind::Damage, [target, amount]) => ProgramEffect::DamageWithResult {
            target: target_value(registers, target.index)?.clone(),
            amount: int_value(registers, amount.index)?,
            result: out.index,
        },
        (ProposalKind::DestroyObjects, [objects, regeneration]) => {
            ProgramEffect::DestroyWithResult {
                objects: bounded_result_objects(registers, *objects)?.to_vec(),
                regeneration_allowed: bool_value(registers, regeneration.index)?,
                result: out.index,
            }
        }
        _ => return Err(EvaluationError::UnsupportedProposal(kind)),
    };
    effects.push(effect);
    Ok(())
}

/// The effect of a token creation, with or without a result.
fn evaluate_creation(
    kind: ProposalKind,
    inputs: &[vizier_rules::Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    match (kind, inputs) {
        (
            ProposalKind::CreateToken,
            [definition, player, count]
            | [definition, player, count, _]
            | [definition, player, count, _, _]
            | [definition, player, count, _, _, _]
            | [definition, player, count, _, _, _, _],
        ) => {
            effects.push(token_creation::evaluate(
                registers,
                inputs,
                [*definition, *player, *count],
            )?);
            Ok(())
        }
        (ProposalKind::CreateTokenCopy, [_, _, _, _] | [_, _, _, _, _] | [_, _, _, _, _, _]) => {
            copy_tokens::evaluate(inputs, registers, effects)
        }
        (ProposalKind::CreateTokenCopy, [target, definition, player]) => {
            effects.push(ProgramEffect::CreateCopyToken {
                definition: token_definition_value(registers, definition.index)?,
                controller: player_value(registers, player.index)?,
                target: target_value(registers, target.index)?.clone(),
            });
            Ok(())
        }
        _ => Err(EvaluationError::UnsupportedProposal(kind)),
    }
}

fn bounded_result_objects(
    registers: &RegisterFile,
    objects: Register,
) -> Result<&[ObjectReference], EvaluationError> {
    let objects = object_set_value(registers, objects.index)?;
    let maximum = vizier_rules::MAXIMUM_BOUNDED_ITEMS;
    if objects.len() > usize::from(maximum) {
        return Err(EvaluationError::SelectionBoundExceeded {
            maximum,
            actual: objects.len(),
        });
    }
    Ok(objects)
}

fn evaluate_native(
    operation_id: u32,
    _inputs: &[vizier_rules::Register],
    _item_bound: u16,
    ruleset: &Ruleset,
    _registers: &RegisterFile,
    _effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    if ruleset.native_registry().get(operation_id).is_none() {
        return Err(EvaluationError::UnregisteredNative(operation_id));
    }
    if !native_registry::is_known(operation_id) {
        return Err(EvaluationError::NativeArguments(operation_id));
    }
    Err(EvaluationError::UnsupportedNative(operation_id))
}

fn granted_keyword(value: i64) -> Result<GrantedKeyword, EvaluationError> {
    GrantedKeyword::from_runtime_tag(value).ok_or(EvaluationError::InvalidGrantedKeyword(value))
}

fn permanent_types(mask: i64) -> Result<Vec<PermanentType>, EvaluationError> {
    let known = PermanentType::ALL
        .iter()
        .fold(0_u8, |bits, permanent_type| {
            bits | permanent_type.runtime_bit()
        });
    let mask = u8::try_from(mask)
        .ok()
        .filter(|mask| *mask != 0 && *mask & !known == 0)
        .ok_or(EvaluationError::InvalidPermanentTypeMask(mask))?;
    Ok(PermanentType::ALL
        .into_iter()
        .filter(|permanent_type| mask & permanent_type.runtime_bit() != 0)
        .collect())
}

fn mana_colors(mask: i64) -> Result<Vec<vizier_content_magic::ManaColor>, EvaluationError> {
    const COLORS: [vizier_content_magic::ManaColor; 5] = [
        vizier_content_magic::ManaColor::White,
        vizier_content_magic::ManaColor::Blue,
        vizier_content_magic::ManaColor::Black,
        vizier_content_magic::ManaColor::Red,
        vizier_content_magic::ManaColor::Green,
    ];
    let known = COLORS
        .iter()
        .fold(0_u8, |bits, color| bits | color.runtime_bit());
    let bits = u8::try_from(mask)
        .ok()
        .filter(|bits| *bits != 0 && *bits & !known == 0)
        .ok_or(EvaluationError::InvalidColorMask(mask))?;
    Ok(COLORS
        .into_iter()
        .filter(|color| bits & color.runtime_bit() != 0)
        .collect())
}

fn basic_land_types(mask: i64) -> Result<Vec<BasicLandType>, EvaluationError> {
    let known = BasicLandType::ALL
        .iter()
        .fold(0_u8, |bits, subtype| bits | subtype.runtime_bit());
    let mask = u8::try_from(mask)
        .ok()
        .filter(|mask| *mask != 0 && *mask & !known == 0)
        .ok_or(EvaluationError::InvalidBasicLandTypeMask(mask))?;
    Ok(BasicLandType::ALL
        .into_iter()
        .filter(|subtype| mask & subtype.runtime_bit() != 0)
        .collect())
}

fn require(
    registers: &RegisterFile,
    register: u16,
    expected: ValueType,
) -> Result<&RuntimeValue, EvaluationError> {
    let value = registers
        .get(register)
        .ok_or(EvaluationError::MissingRegister(register))?;
    if value.value_type() != expected {
        return Err(EvaluationError::RegisterType {
            register,
            expected,
            actual: value.value_type(),
        });
    }
    Ok(value)
}

include!("evaluator_register_values.rs");
