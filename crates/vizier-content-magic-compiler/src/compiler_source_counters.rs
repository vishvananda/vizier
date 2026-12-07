use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register,
    RestrictionKind, SelectorKind, ValueType,
};

use crate::ability_spec::{activated_effects, ordinary_activation};
use crate::{
    AbilityAst, CounterChangeAmount, CounterKind, EffectRecipient, EffectSpec, ManaCostExpr,
    SourceTapCondition, TargetSpecPredicate, TriggerConditionSpec, TriggerControllerScope,
    TriggerEventKind, TriggerSpec, TriggerStep, TriggerSubject,
};
#[cfg(test)]
use crate::{ActivationTiming, SourceCounterCostSpec};

#[path = "compiler_source_counter_activated.rs"]
mod activated;
#[cfg(feature = "oracle-grammar")]
pub(crate) use activated::delayed_spell_cast_counter;
#[path = "compiler_source_counters_color_choice.rs"]
mod color_choice;
#[cfg(feature = "oracle-grammar")]
pub(crate) use color_choice::counter_color_activation;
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

pub(crate) fn upkeep_source_combat_counter(
    trigger: crate::TriggerSpec,
    counter: CounterKind,
) -> (AbilityAst, &'static str, &'static str) {
    let change = |amount| EffectSpec::ChangeSourceCounters {
        counter,
        amount: crate::ResolutionNumberExpression::Constant(amount),
        maximum: None,
    };
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::Conditional {
                condition: crate::EffectCondition::ObjectBlockedOrWasBlockedSinceLastUpkeep,
                effect: Box::new(change(1)),
                otherwise: Some(Box::new(change(-1))),
            }],
        ),
        "trigger.upkeep_conditional_source_counter",
        "counter.change_source_by_combat_history",
    )
}

#[cfg(test)]
#[path = "compiler_cumulative_upkeep_counter.rs"]
pub(crate) mod cumulative_upkeep_counter;

pub(crate) fn cumulative_upkeep_ast(
    cost: ManaCostExpr,
    counter: CounterKind,
    preparation: bool,
    decline_effect: EffectSpec,
) -> AbilityAst {
    cumulative_upkeep_payment_ast(
        crate::ResolutionPaymentCostSpec::PerSourceCounter { cost, counter },
        counter,
        preparation,
        decline_effect,
    )
}

pub(crate) fn cumulative_upkeep_payment_ast(
    cost: crate::ResolutionPaymentCostSpec,
    counter: CounterKind,
    preparation: bool,
    decline_effect: EffectSpec,
) -> AbilityAst {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.resolution_payment = Some(crate::ResolutionPaymentSpec {
        cost,
        payer: crate::TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Declined,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: preparation
            .then_some(vec![EffectSpec::ChangeSourceCounters {
                counter,
                amount: crate::ResolutionNumberExpression::Constant(1),
                maximum: None,
            }])
            .unwrap_or_default(),
        alternate_effects: Vec::new(),
    });
    crate::ability_spec::trigger_ast(trigger, vec![decline_effect])
}

pub(crate) fn cumulative_upkeep_sacrifice_land() -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.resolution_payment = Some(crate::ResolutionPaymentSpec {
        cost: crate::ResolutionPaymentCostSpec::MoveSelectedPermanents {
            mandatory: false,
            destination: crate::AbilityZone::Graveyard,
            selection: crate::ability_spec::ResolutionPermanentSelectionSpec {
                permanent_types: vec![crate::PermanentType::Land],
                required_subtypes: Vec::new(),
                color: None,
                tapped: None,
                excluded_keywords: Vec::new(),
                controller: Some(crate::TriggerPlayer::AbilityController),
                creator: None,
            },
            quantity_variable: 0,
            minimum: 0,
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            exact_source_counter: Some(CounterKind::Age),
        },
        payer: crate::TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: vec![EffectSpec::ChangeSourceCounters {
            counter: CounterKind::Age,
            amount: crate::ResolutionNumberExpression::Constant(1),
            maximum: None,
        }],
        alternate_effects: vec![EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice],
    });
    (
        crate::ability_spec::trigger_ast(trigger, Vec::new()),
        "keyword.cumulative_upkeep_sacrifice_land",
        "upkeep.cumulative_sacrifice_land_payment",
    )
}

pub(crate) fn remove_source_counter_then_sacrifice(
    trigger: crate::TriggerSpec,
    counter: CounterKind,
) -> (AbilityAst, &'static str, &'static str) {
    let effects = vec![
        EffectSpec::ChangeSourceCounters {
            counter,
            amount: crate::ResolutionNumberExpression::Constant(-1),
            maximum: None,
        },
        EffectSpec::Conditional {
            condition: crate::EffectCondition::Not(Box::new(
                crate::EffectCondition::SourceCounterCountAfterChangeAtLeast {
                    counter,
                    change: -1,
                    threshold: 1,
                },
            )),
            effect: Box::new(EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice),
            otherwise: None,
        },
    ];
    (
        crate::ability_spec::trigger_ast(trigger, effects),
        "trigger.upkeep_remove_counter_sacrifice_if_empty",
        "counter.remove_source_then_sacrifice_at_zero",
    )
}

pub(crate) fn end_step_destroy_and_damage(
    trigger: TriggerSpec,
    counter: CounterKind,
    regeneration_allowed: bool,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Source,
                    regeneration_allowed,
                },
                EffectSpec::SetChangeBySourceCounters {
                    counter,
                    proposal: ProposalKind::Damage,
                    permanent_types: Vec::new(),
                    players: false,
                },
            ],
        ),
        "trigger.end_step_source_destroy_and_counter_damage",
        "counter.source_count_damage_to_controller",
    )
}

pub(crate) fn step_each_player_counter_damage(
    trigger: TriggerSpec,
    counter: CounterKind,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![crate::AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::SetChangeBySourceCounters {
                counter,
                proposal: ProposalKind::Damage,
                permanent_types: Vec::new(),
                players: true,
            }],
            duration: None,
        },
        "trigger.step_each_player_change_by_source_counters",
        "counter.source_count_player_change",
    )
}

pub(crate) fn target_damage_with_counter_cost(
    counter: CounterKind,
) -> (AbilityAst, &'static str, &'static str) {
    let mana = ManaCostExpr {
        symbols: vec![crate::ManaSymbol::Variable, crate::ManaSymbol::Variable],
    };
    let mut activation = ordinary_activation(mana, true);
    activation.variable_mana_cost_counter = Some(counter);
    (
        activated_effects(
            activation,
            vec![crate::ability_spec::one(TargetSpecPredicate::Any)],
            vec![EffectSpec::SourceCounterDamage {
                counter,
                recipient: EffectRecipient::Target,
            }],
            None,
        ),
        "activated.source_counter_damage_to_target",
        "counter.source_count_target_damage",
    )
}

pub(crate) fn source_counter_life(
    activation: crate::ActivationSpec,
    counter: crate::CounterKind,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            Vec::new(),
            vec![EffectSpec::SetChangeBySourceCounters {
                counter,
                proposal: ProposalKind::LifeChange,
                permanent_types: Vec::new(),
                players: false,
            }],
            None,
        ),
        "activated.source_counter_life_gain",
        "counter.source_count_controller_life",
    )
}

pub(crate) fn counter_backed_self_prevention(
    counter: CounterKind,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticCounterBackedSelfPrevention {
            counter,
        }),
        "static.counter_backed_self_prevention",
        "damage.prevention.source_counter",
    )
}

pub(crate) fn combat_participation_removal(
    scope: TriggerControllerScope,
    counter: CounterKind,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::StepOrPhase,
                step: Some(TriggerStep::EndOfCombat),
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: Some(
                    TriggerConditionSpec::SourceAttackedOrBlockedThisCombat,
                ),
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: scope,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::ChangeSourceCounters {
                counter,
                amount: crate::ResolutionNumberExpression::Constant(-1),
                maximum: None,
            }],
        ),
        "trigger.end_of_combat_participated_change_source_counter",
        "trigger.combat_participation_counter_change",
    )
}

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

pub(super) fn counters_equal_to_controller_damage(
    counter: CounterKind,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::Damage,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::DamageRecipientController,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::AddSourceCountersEqualToCapturedDamage { counter }],
        ),
        "trigger.controller_damage_add_source_counters",
        "trigger.controller_damage_source_counters",
    )
}

fn lower_controller_damage_counter_effect(effect: &EffectSpec) -> Option<Program> {
    match effect {
        EffectSpec::AddSourceCountersEqualToCapturedDamage { counter } => Some(
            source_counter_change_program(*counter, None, None, ProgramKind::TriggerResolution),
        ),
        _ => None,
    }
}

pub(super) fn count_creature_deaths_at_end_step(
    scope: TriggerControllerScope,
    counter: CounterKind,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::step_trigger_ast(
            TriggerStep::End,
            scope,
            SourceTapCondition::Any,
            EffectSpec::AddSourceCountersForCreaturesDiedThisTurn { counter },
        ),
        "trigger.each_end_step_add_source_counters_for_creatures_died_this_turn",
        "trigger.death_history_source_counters",
    )
}

fn lower_death_history_counter_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::AddSourceCountersForCreaturesDiedThisTurn { counter } = effect else {
        return None;
    };
    Some(death_history_counter_program(*counter))
}

include!("compiler_source_counter_set_change.rs");
