use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register,
    RestrictionKind, SelectorKind, ValueType,
};

#[cfg(test)]
use crate::{ActivationTiming, SourceCounterCostSpec};
use crate::{CounterChangeAmount, CounterKind, EffectRecipient, EffectSpec};

#[path = "compiler_source_counters_color_choice.rs"]
mod color_choice;
#[path = "compiler_source_counters_fixed_lower.rs"]
mod fixed_lower;
use fixed_lower::lower_fixed_counter_effect;
#[path = "compiler_source_counters_attached_damage.rs"]
mod attached_damage;
#[path = "compiler_source_counters_attached_player_damage.rs"]
pub(crate) mod attached_player_damage;
#[path = "compiler_source_counters_attached_threshold.rs"]
pub(crate) mod attached_threshold;
#[path = "compiler_resolution_counter_payment.rs"]
pub(super) mod payment;
#[path = "compiler_source_counters_programs.rs"]
mod programs;
use programs::source_counter_change_program;

pub(super) fn lower_counter_color_effects(spec: &crate::AbilitySpec) -> Option<Program> {
    color_choice::lower_composed_effects(spec)
}

pub(super) fn lower_composed_effects(spec: &crate::AbilitySpec) -> Option<Program> {
    if let Some(program) = programs::attached_event_source_change(spec) {
        return Some(program);
    }

    if let Some(program) = attached_threshold::lower(spec)
        .or_else(|| crate::compiler_fading::lower_counter_fallback(spec))
    {
        return Some(program);
    }
    if let Some(program) = counter_removal_then_sacrifice(spec) {
        return Some(program);
    }
    if let [
        EffectSpec::DestroyObject {
            recipient: EffectRecipient::Source,
            regeneration_allowed,
        },
        EffectSpec::SetChangeBySourceCounters {
            counter,
            proposal: ProposalKind::Damage,
            permanent_types,
            players: false,
        },
    ] = spec.effects.as_slice()
        && permanent_types.is_empty()
    {
        return Some(programs::source_destroy_and_counter_damage(
            *counter,
            *regeneration_allowed,
            spec.kind,
        ));
    }
    if let [
        EffectSpec::ChangeSourceCounters {
            counter,
            amount: crate::ResolutionNumberExpression::Constant(amount),
            maximum: None,
        },
        EffectSpec::Conditional {
            condition:
                crate::EffectCondition::SourceCounterCountAfterChangeAtLeast {
                    counter: condition_counter,
                    change,
                    threshold,
                },
            effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
        && counter == condition_counter
        && *amount == *change
        && *amount > 0
        && matches!(
            effect.as_ref(),
            EffectSpec::DestroyObject {
                recipient: EffectRecipient::Source,
                regeneration_allowed: true,
            }
        )
    {
        return Some(counter_then_destroy_program(
            *counter,
            u32::try_from(*amount).ok()?,
            *threshold,
        ));
    }
    let [
        EffectSpec::Conditional {
            condition: crate::EffectCondition::ObjectBlockedOrWasBlockedSinceLastUpkeep,
            effect,
            otherwise: Some(otherwise),
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let (
        EffectSpec::ChangeSourceCounters {
            counter: positive_counter,
            amount: crate::ResolutionNumberExpression::Constant(1),
            maximum: None,
        },
        EffectSpec::ChangeSourceCounters {
            counter: negative_counter,
            amount: crate::ResolutionNumberExpression::Constant(-1),
            maximum: None,
        },
    ) = (effect.as_ref(), otherwise.as_ref())
    else {
        return None;
    };
    (positive_counter == negative_counter)
        .then(|| programs::conditional_source_counter(*positive_counter, spec.kind))
}

#[cfg(test)]
#[path = "compiler_cumulative_upkeep_counter.rs"]
pub(crate) mod cumulative_upkeep_counter;

pub(super) fn lower_effect(effect: &EffectSpec, kind: crate::AbilityKind) -> Option<Program> {
    crate::compiler_revolt::lower_entry(effect, kind)
        .or_else(|| crate::compiler_morbid::lower_entry(effect, kind))
        .or_else(|| lower_controller_damage_counter_effect(effect))
        .or_else(|| lower_death_history_counter_effect(effect))
        .or_else(|| lower_fixed_counter_effect(effect, kind))
}

fn object_value_counter_change_program(counter: CounterKind, kind: crate::AbilityKind) -> Program {
    let source = Register::new(0, ValueType::Target);
    let object = Register::new(1, ValueType::Object);
    let counter_kind = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: if kind == crate::AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![source, object],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CounterChangeProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ObjectManaValue,
                inputs: vec![object],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![source, counter_kind, amount],
            },
            Operation::Return,
        ],
    }
}

fn target_counter_change_by_mana_value_program(counter: CounterKind, kind: ProgramKind) -> Program {
    let target = Register::new(0, ValueType::Target);
    let amount = Register::new(1, ValueType::Int);
    let counter_kind = Register::new(2, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::CounterChangeProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::TargetManaValue,
                inputs: vec![target],
            },
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![target, counter_kind, amount],
            },
            Operation::Return,
        ],
    }
}

include!("compiler_source_counter_threshold.rs");

fn fixed_entry_counter_program(counter: CounterKind, count: u32) -> Program {
    let incoming = Register::new(0, ValueType::Target);
    let counter_kind = Register::new(1, ValueType::Int);
    let count_register = Register::new(2, ValueType::Int);
    entry_counter_program(
        vec![incoming],
        incoming,
        counter_kind,
        count_register,
        counter,
        Some(i64::from(count)),
    )
}

fn variable_entry_counter_program(counter: CounterKind) -> Program {
    let incoming = Register::new(0, ValueType::Target);
    let chosen_x = Register::new(1, ValueType::Int);
    let counter_kind = Register::new(2, ValueType::Int);
    entry_counter_program(
        vec![incoming, chosen_x],
        incoming,
        counter_kind,
        chosen_x,
        counter,
        None,
    )
}

fn entry_counter_program(
    parameters: Vec<Register>,
    incoming: Register,
    counter_kind: Register,
    count_register: Register,
    counter: CounterKind,
    fixed_count: Option<i64>,
) -> Program {
    let mut operations = vec![Operation::ConstInt {
        out: counter_kind,
        value: counter.runtime_tag(),
    }];
    if let Some(count) = fixed_count {
        operations.push(Operation::ConstInt {
            out: count_register,
            value: count,
        });
    }
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::PutEntryCounters,
            inputs: vec![incoming, counter_kind, count_register],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::PutEntryCounters,
        )]),
        operations,
    }
}

fn lower_controller_damage_counter_effect(effect: &EffectSpec) -> Option<Program> {
    match effect {
        EffectSpec::AddSourceCountersEqualToCapturedDamage { counter } => Some(
            source_counter_change_program(*counter, None, None, ProgramKind::TriggerResolution),
        ),
        _ => None,
    }
}

fn lower_death_history_counter_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::AddSourceCountersForCreaturesDiedThisTurn { counter } = effect else {
        return None;
    };
    Some(death_history_counter_program(*counter))
}

include!("compiler_source_counter_set_change.rs");
