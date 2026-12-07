//! One analysis owns scheduled resolution, its companion, and its captures.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationKind,
    IR_VERSION, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind,
    Register, ScheduleBoundaryKind, SelectorKind, ValueType,
};

use super::resolution::{self, Immediate, Recipient, Registration};
use super::{
    DELAYED_TARGET_CAPTURE, DelayedTiming, SCHEDULED_OBJECT_CAPTURE, ScheduledAction,
    ScheduledFollowup, ScheduledLink, active_player_object_set_link,
    active_player_scheduled_object_set_program, delayed_destroy_program, schedule_linked_program,
    scheduled_destroy_program, target_effects_and_scheduled_source,
};
use crate::compiler_continuous_effect::{
    SOURCE_RELEASE_CONTROLLER_CAPTURE, captured_controller_contribution_at_capture,
    captured_power_toughness_contribution_at_capture, constant_keyword_contribution_for_capture,
    constant_power_toughness_contribution_for_capture, duration_kind,
};
use crate::{
    AbilityKind, AbilitySpec, AbilityZone, EffectCondition, EffectDuration, EffectRecipient,
    EffectSpec, NumberExpr, ScheduledObjectAction, ScheduledPayload, ZoneMoveDestination,
};

#[path = "compiler_schedule_plan/attached_aura_return.rs"]
mod attached_aura_return;
#[path = "compiler_schedule_plan/card.rs"]
mod card;
#[path = "compiler_schedule_plan/damage_life_gain.rs"]
mod damage_life_gain;
#[path = "compiler_schedule_plan_ice.rs"]
mod ice;
#[path = "compiler_schedule_plan_registers.rs"]
mod registers;
#[path = "compiler_schedule_plan/selected_exile.rs"]
pub(crate) mod selected_exile;
pub(crate) use registers::maximum_register_index;
#[path = "compiler_schedule_plan_token_creation.rs"]
mod token_creation;
#[path = "compiler_schedule_plan/unearth.rs"]
mod unearth;

pub(crate) struct ScheduledPlan {
    pub primary: Program,
    pub linked: ScheduledLink,
    pub continuous_programs: Vec<Program>,
}

impl ScheduledPlan {
    pub(crate) fn new(primary: Program, timing: DelayedTiming, action: ScheduledAction) -> Self {
        Self {
            primary,
            linked: ScheduledLink {
                timing,
                action,
                followup: None,
            },
            continuous_programs: Vec::new(),
        }
    }

    fn with_followup(mut self, followup: ScheduledFollowup) -> Self {
        self.linked.followup = Some(followup);
        self
    }
}

pub(crate) fn analyze_checked(spec: &AbilitySpec) -> Result<Option<ScheduledPlan>, String> {
    let plan = analyze(spec);
    if plan.is_none() && spec.effects.iter().any(contains_schedule) {
        return Err(
            "unsupported scheduling binding, immediate effects, or delayed condition".into(),
        );
    }
    Ok(plan)
}

fn contains_schedule(effect: &EffectSpec) -> bool {
    match effect {
        EffectSpec::ScheduleEffect { .. }
        | EffectSpec::DestroyObjectSet {
            method: crate::ObjectSetDestruction::Scheduled(_),
            ..
        }
        | EffectSpec::CombatTargetPayment { .. }
        | EffectSpec::CreateDelayedDestroy
        | EffectSpec::CreateDelayedZoneChangeTrigger { .. }
        | EffectSpec::DelayedTrigger { .. }
        | EffectSpec::LibraryTop(crate::LibraryTopAction::ExileFaceDownToHandAtNextEndStep) => true,
        EffectSpec::Conditional {
            effect, otherwise, ..
        } => contains_schedule(effect) || otherwise.as_deref().is_some_and(contains_schedule),
        EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
            followup: Some(crate::SourceMovementFollowup::Effects(effects)),
            ..
        })) => effects.iter().any(contains_schedule),
        EffectSpec::BinaryBranch {
            success, failure, ..
        } => success.iter().chain(failure).any(contains_schedule),
        _ => false,
    }
}

pub(crate) fn analyze(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    if let Some(plan) = selected_exile::analyze(spec) {
        return Some(plan);
    }
    if let Some(plan) = crate::compiler_linked_exile::delayed_plan(spec) {
        return Some(plan);
    }
    if let Some(plan) = crate::compiler_mobilize::schedule_plan(spec) {
        return Some(plan);
    }
    if let Some(plan) = damage_life_gain::analyze(spec) {
        return Some(plan);
    }
    if let Some(plan) = crate::compiler_myriad::schedule_plan(spec) {
        return Some(plan);
    }
    if let Some(plan) = crate::compiler_token_copy_exceptions::schedule(spec) {
        return Some(plan);
    }
    if let Some(plan) = unearth::analyze(spec).or_else(|| crate::compiler_warp::schedule_plan(spec))
    {
        return Some(plan);
    }
    if let Some(plan) = card::source_sacrifice_damage(spec) {
        return Some(plan);
    }
    if let Some(plan) = card::enchanted_combat_destroy_counter(spec) {
        return Some(plan);
    }
    if let Some(plan) = targeted_unblocked_counter_schedule(spec) {
        return Some(plan);
    }
    if let Some(plan) = ice::targeted_snow_landwalk_return(spec) {
        return Some(plan);
    }
    if let Some(plan) = targeted_delayed_unblocked_attacker(spec) {
        return Some(plan);
    }
    if let Some(plan) = delayed_unblocked_attacker(spec) {
        return Some(plan);
    }
    if let Some(plan) = exile_top_card_face_down_schedule(spec) {
        return Some(plan);
    }
    if let Some(plan) = super::combat_block_rule_schedule(spec) {
        return Some(plan);
    }
    if let Some(plan) = combat_block_trigger_schedule(spec) {
        return Some(plan);
    }
    if let Some(plan) = combat_target_payment(spec) {
        return Some(plan);
    }
    if let Some(plan) = prevention_counter_schedule(spec) {
        return Some(plan);
    }
    if let Some(linked) = active_player_object_set_link(spec) {
        return Some(ScheduledPlan {
            primary: active_player_scheduled_object_set_program(spec, &linked)?,
            linked,
            continuous_programs: Vec::new(),
        });
    }
    if let Some(plan) = targeted_related_schedule(spec) {
        return Some(plan);
    }
    if let Some(plan) = target_delayed_effect_schedule(spec) {
        return Some(plan);
    }
    attached_aura_return::analyze(spec)
        .or_else(|| super::token_lifecycle::analyze(spec))
        .or_else(|| capture_free_effect_schedule(spec))
        .or_else(|| token_creation::activated_token_creation(spec))
        .or_else(|| capture_free_schedule(spec))
        .or_else(|| source_amount_schedule(spec))
        .or_else(|| super::mana_next_spell::analyze(spec))
        .or_else(|| super::mana_next_spell::delayed_spell_cast_schedule(spec))
        .or_else(|| captured_schedule(spec))
}

include!("compiler_schedule_target_delayed.rs");

fn targeted_related_schedule(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    let [
        EffectSpec::ScheduleEffect {
            unless_paid: None,
            boundary,
            effect: crate::ScheduledPayload::Resolve(effect),
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let EffectSpec::DestroyRelatedObjects {
        selector,
        regeneration_allowed,
    } = effect.as_ref()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Spell
        || spec.activation.is_some()
        || spec.trigger.is_some()
        || spec.duration.is_some()
        || target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || selector.subject != EffectRecipient::Source
    {
        return None;
    }
    Some(ScheduledPlan::new(
        super::targeted_related_destroy_program(*boundary),
        DelayedTiming::Boundary(*boundary),
        ScheduledAction::DestroyRelatedObjectSet {
            selector: selector.clone(),
            regeneration_allowed: *regeneration_allowed,
        },
    ))
}

pub(crate) fn untap_then_repeated_block_pump(
    selector: crate::ObjectSetSelector,
) -> (crate::AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![
                EffectSpec::SetChosenObjectsTapped {
                    tapped: Some(false),
                    selector: Some(selector),
                    combat_roles: Vec::new(),
                    restrict_next_untap: false,
                },
                EffectSpec::DelayedTrigger {
                    event: crate::TriggerEventKind::BecomesBlocking,
                    effect: Box::new(EffectSpec::Pump {
                        power: NumberExpr::Constant(0),
                        toughness: NumberExpr::Constant(1),
                        recipient: EffectRecipient::Source,
                    }),
                },
            ],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "spell.untap_then_delayed_combat_block_pump",
        "trigger.delayed_combat_block_pump",
    )
}

fn combat_block_trigger_schedule(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    let is_spell = spec.kind == AbilityKind::Spell
        && spec.activation.is_none()
        && spec.trigger.is_none()
        && spec.duration == Some(EffectDuration::UntilEndOfTurn);
    let is_beginning_combat_trigger = spec.kind == AbilityKind::Triggered
        && spec.activation.is_none()
        && spec.duration.is_none()
        && spec.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == crate::TriggerEventKind::StepOrPhase
                && trigger.step == Some(crate::TriggerStep::BeginningOfCombat)
                && trigger.subject == crate::TriggerSubject::Source
                && trigger.controller_scope == crate::TriggerControllerScope::Any
                && trigger.resolution_payment.as_ref().is_some_and(|payment| {
                    payment.effect_on == crate::ResolutionPaymentOutcome::Declined
                        && payment.alternate_effects.is_empty()
                })
        });
    if (!is_spell && !is_beginning_combat_trigger) || !spec.targets.is_empty() {
        return None;
    }
    let (untap, event, effect) = match spec.effects.as_slice() {
        [EffectSpec::DelayedTrigger { event, effect }] => (None, event, effect),
        [
            EffectSpec::SetChosenObjectsTapped {
                tapped: Some(false),
                selector: Some(selector),
                combat_roles,
                restrict_next_untap: false,
            },
            EffectSpec::DelayedTrigger { event, effect },
        ] if combat_roles.is_empty() => (Some(selector), event, effect),
        _ => return None,
    };
    if *event != crate::TriggerEventKind::BecomesBlocking {
        return None;
    }
    let source_pump = matches!(
        effect.as_ref(),
        EffectSpec::Pump {
            power: NumberExpr::Constant(0),
            toughness: NumberExpr::Constant(1),
            recipient: EffectRecipient::Source,
        }
    );
    let delayed_related_keyword = matches!(
        effect.as_ref(),
        EffectSpec::RelatedObjectsGainKeyword {
            selector: crate::RelatedObjectSetSelector {
                subject: EffectRecipient::Source,
                relation: crate::ObjectRelationKind::CombatOpponent,
                filters,
            },
            ..
        } if filters.is_empty()
    );
    if (is_spell && !source_pump) || (is_beginning_combat_trigger && !delayed_related_keyword) {
        return None;
    }
    let primary = match untap {
        Some(selector) => untap_then_combat_block_schedule(selector)?,
        None => resolution::lower(
            Recipient::Source,
            Immediate::None,
            Registration::CombatBlock,
            DurationKind::UntilEndOfTurn,
        )?,
    };
    let mut plan = ScheduledPlan::new(
        primary,
        DelayedTiming::CombatBlock,
        ScheduledAction::Effect(effect.as_ref().clone()),
    );
    if is_spell {
        plan.primary.captures = crate::compiler_continuous_effect::source_pump_captures();
        plan.continuous_programs =
            vec![crate::compiler_continuous_effect::source_pump_contribution()];
    } else {
        plan.primary.kind = ProgramKind::TriggerResolution;
        plan.primary.captures = crate::compiler_continuous_effect::captured_keyword_captures();
        plan.continuous_programs =
            vec![crate::compiler_continuous_effect::captured_keyword_contribution()];
    }
    Some(plan)
}

fn untap_then_combat_block_schedule(selector: &crate::ObjectSetSelector) -> Option<Program> {
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let controller = Register::new(2, ValueType::Player);
    let mut registers = crate::compiler_object_set::RegisterAllocator::after(controller);
    let mut operations = crate::compiler_object_set::set_tapped_operations(
        selector,
        Some(source),
        Some((EffectRecipient::AbilityController, controller)),
        false,
        &mut registers,
    )?;
    let target = registers.next(ValueType::Target);
    let duration = registers.next(ValueType::Duration);
    operations.extend([
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::AsTarget {
            out: target,
            input: source,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            inputs: vec![ability, target, duration],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, ability, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::SetObjectTapped),
            Capability::CoreAction(ActionKind::CreateDelayedTriggeredAbility),
        ]),
        operations,
    })
}

fn exile_top_card_face_down_schedule(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    if spec.kind != AbilityKind::Activated
        || spec.activation.is_none()
        || !spec.targets.is_empty()
        || spec.effects.as_slice()
            != [EffectSpec::LibraryTop(
                crate::LibraryTopAction::ExileFaceDownToHandAtNextEndStep,
            )]
    {
        return None;
    }
    Some(ScheduledPlan::new(
        top_card_face_down_schedule_program(),
        DelayedTiming::Boundary(ScheduleBoundaryKind::controller(
            vizier_rules::ScheduleStep::End,
        )),
        ScheduledAction::MoveCapturedExileSuccessorToHand,
    ))
}

fn top_card_face_down_schedule_program() -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let controller = Register::new(1, ValueType::Player);
    let library = Register::new(2, ValueType::Region);
    let exile = Register::new(3, ValueType::Region);
    let one = Register::new(4, ValueType::Int);
    let objects = Register::new(5, ValueType::ObjectSet);
    let object = Register::new(6, ValueType::Object);
    let target = Register::new(7, ValueType::Target);
    let boundary = Register::new(8, ValueType::ScheduleBoundary);
    let face_down = Register::new(9, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability, controller],
        captures: vec![CaptureSpec {
            tag: SCHEDULED_OBJECT_CAPTURE,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::CoreAction(ActionKind::MoveAttachedObject),
            Capability::CoreAction(ActionKind::ScheduleProgram),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: library,
                kind: vizier_rules::RegionKind::Library,
                owner: Some(controller),
            },
            Operation::ResolveRegion {
                out: exile,
                kind: vizier_rules::RegionKind::Exile,
                owner: None,
            },
            Operation::ConstInt { out: one, value: 1 },
            Operation::Select {
                out: objects,
                selector: SelectorKind::TopObjectsInRegion,
                inputs: vec![library, one],
                maximum: 1,
            },
            Operation::ForEach {
                collection: objects,
                item: object,
                maximum: 1,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::Capture {
                        capture_tag: SCHEDULED_OBJECT_CAPTURE,
                        value: object,
                    },
                    Operation::AsTarget {
                        out: target,
                        input: object,
                    },
                    Operation::ConstBool {
                        out: face_down,
                        value: true,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::MoveAttachedObject,
                        inputs: vec![target, exile, controller, face_down],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
            },
            // The end-step trigger can exist without a card to return.
            Operation::ConstScheduleBoundary {
                out: boundary,
                value: ScheduleBoundaryKind::controller(vizier_rules::ScheduleStep::End),
            },
            Operation::ApplyAction {
                kind: ActionKind::ScheduleProgram,
                inputs: vec![ability, boundary],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

fn targeted_delayed_unblocked_attacker(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    if spec.kind != AbilityKind::Activated
        || spec.activation.is_none()
        || spec.trigger.is_some()
        || spec.mode_choice.is_some()
        || spec.targets.len() != 1
        || !crate::compiler_delayed_life_gain::is_delayed_effects(&spec.effects)
    {
        return None;
    }
    let duration = spec.duration.as_ref()?;
    Some(ScheduledPlan::new(
        crate::compiler_delayed_life_gain::schedule_program(duration),
        DelayedTiming::TargetAttackerUnblocked,
        ScheduledAction::Effects(crate::compiler_delayed_life_gain::delayed_effects()),
    ))
}

fn delayed_unblocked_attacker(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    if spec.kind != AbilityKind::Spell
        || spec.activation.is_some()
        || spec.trigger.is_some()
        || !spec.targets.is_empty()
        || spec.effects.len() != 1
    {
        return None;
    }
    let duration = spec.duration.as_ref()?;
    let [EffectSpec::DealPowerDamageToTargetAndPreventCombatDamage] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(ScheduledPlan::new(
        crate::compiler_combat_partition::delayed_unblocked_program(duration),
        DelayedTiming::AttackerUnblocked,
        ScheduledAction::Effect(EffectSpec::DealPowerDamageToTargetAndPreventCombatDamage),
    ))
}

fn prevention_counter_schedule(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
            amount: crate::DamagePreventionAmount::Next(crate::NumberExpr::Constant(shield)),
            subject: crate::DamagePreventionSubject::Recipient(EffectRecipient::Target),
            source: crate::DamageSourceSpec::Any,
            kind: crate::PreventedDamageKind::Any,
            rider: crate::DamagePreventionRider::PutCountersEqualToPrevented { counter, per },
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Spell
        || spec.activation.is_some()
        || spec.trigger.is_some()
        || spec.duration.is_some()
        || *shield <= 0
        || *per <= 0
        || spec.targets.len() != 1
        || spec.targets[0].minimum != 1
        || spec.targets[0].maximum != 1
        || !spec.targets[0].distinct
        || !crate::compiler_prevention_target::counter_rider_target(&spec.targets[0].predicate)
    {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let amount = Register::new(2, ValueType::Int);
    let counter_kind = Register::new(3, ValueType::Int);
    let per_counter = Register::new(4, ValueType::Int);
    Some(ScheduledPlan::new(
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![target, ability],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::TargetValidation,
                Capability::CoreAction(ActionKind::PreventionShieldWithCounterRider),
            ]),
            operations: vec![
                Operation::ValidateTarget {
                    target,
                    target_spec: 1,
                },
                Operation::ConstInt {
                    out: amount,
                    value: *shield,
                },
                Operation::ConstInt {
                    out: counter_kind,
                    value: counter.runtime_tag(),
                },
                Operation::ConstInt {
                    out: per_counter,
                    value: *per,
                },
                Operation::ApplyAction {
                    kind: ActionKind::PreventionShieldWithCounterRider,
                    inputs: vec![target, amount, counter_kind, per_counter, ability],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        },
        DelayedTiming::Boundary(ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End)),
        ScheduledAction::PreventionCounter {
            counter: *counter,
            per: *per,
        },
    ))
}

fn combat_target_payment(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    let [
        EffectSpec::CombatTargetPayment {
            full_payment,
            partial_payment,
            unpaid_blockers_gain_first_strike: false,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Spell
        || spec.activation.is_some()
        || spec.trigger.is_some()
        || spec.duration.is_some()
        || spec.targets.len() != 1
        || spec.targets[0].minimum != 0
        || spec.targets[0].maximum > MAXIMUM_BOUNDED_ITEMS
        || !spec.targets[0].distinct
    {
        return None;
    }
    Some(ScheduledPlan::new(
        combat_target_payment_program(spec.targets[0].maximum, *full_payment, *partial_payment),
        DelayedTiming::Boundary(ScheduleBoundaryKind::any(
            vizier_rules::ScheduleStep::EndOfCombat,
        )),
        ScheduledAction::DestroyTarget { condition: None },
    ))
}

fn combat_target_payment_program(maximum: u16, full: i64, partial: i64) -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let targets = Register::new(1, ValueType::TargetSet);
    let full_payment = Register::new(2, ValueType::Int);
    let partial_payment = Register::new(3, ValueType::Int);
    let grant_first_strike = Register::new(4, ValueType::Bool);
    let action = ActionKind::CombatTargetPaymentChoice;
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: crate::compiler_continuous_captures::target_effect_captures(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::StateQuery,
            Capability::CoreAction(action),
        ]),
        operations: vec![
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargets,
                inputs: vec![ability],
                maximum,
            },
            Operation::ConstInt {
                out: full_payment,
                value: full,
            },
            Operation::ConstInt {
                out: partial_payment,
                value: partial,
            },
            Operation::ConstBool {
                out: grant_first_strike,
                value: false,
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![
                    ability,
                    targets,
                    full_payment,
                    partial_payment,
                    grant_first_strike,
                ],
                continuation_slot: Some(0),
                item_bound: maximum,
            },
            Operation::Return,
        ],
    }
}

fn capture_free_effect_schedule(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    let (scheduled, immediate) = spec.effects.split_last()?;
    let EffectSpec::ScheduleEffect {
        unless_paid: None,
        boundary,
        effect: crate::ScheduledPayload::Resolve(effect),
    } = scheduled
    else {
        return None;
    };
    if super::capture_free_payload(std::slice::from_ref(effect.as_ref())).is_none()
        || immediate.is_empty()
    {
        return None;
    }
    let mut immediate_spec = spec.clone();
    immediate_spec.effects = immediate.to_vec();
    let mut primary = crate::compiler::lower_spec(&immediate_spec);
    append_capture_free_schedule(&mut primary, *boundary)?;
    let linked = ScheduledLink {
        timing: DelayedTiming::Boundary(*boundary),
        action: ScheduledAction::Effect(effect.as_ref().clone()),
        followup: None,
    };
    let delayed_continuous =
        crate::compiler_continuous_effect::contributions(&super::linked_spec(&linked));
    for capture in delayed_continuous
        .iter()
        .flat_map(|program| program.captures.iter())
    {
        if !primary.captures.contains(capture) {
            primary.captures.push(*capture);
        }
    }
    let mut continuous_programs = crate::compiler_continuous_effect::contributions(&immediate_spec);
    continuous_programs.extend(delayed_continuous);
    Some(ScheduledPlan {
        primary,
        linked,
        continuous_programs,
    })
}

fn capture_free_schedule(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    if !matches!(spec.kind, AbilityKind::Spell | AbilityKind::Triggered) {
        return None;
    }
    let mut followup = None;
    let (boundary, action, primary) = match spec.effects.as_slice() {
        // A scheduled return under the source controller's control captures the
        // observed card, and the payload arms the loss-of-control sacrifice.
        [
            EffectSpec::ScheduleEffect {
                unless_paid: None,
                boundary,
                effect: crate::ScheduledPayload::Resolve(effect),
            },
            EffectSpec::LinkedObjectControlLossSacrifice,
        ] if spec.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == crate::TriggerEventKind::ZoneChange
                && trigger.from_zone == Some(crate::AbilityZone::Battlefield)
                && trigger.to_zone == Some(crate::AbilityZone::Graveyard)
        }) && matches!(
            effect.as_ref(),
            EffectSpec::Primitive(crate::EffectPrimitive::MoveResolutionObject {
                object: 0,
                destination: ZoneMoveDestination::SourceControllerBattlefield,
                entry: None,
            })
        ) =>
        {
            followup = Some(ScheduledFollowup::SacrificeOnSourceControlLoss);
            (
                *boundary,
                ScheduledAction::ReturnGraveyardSuccessorToBattlefield,
                scheduled_destroy_program(*boundary),
            )
        }
        [
            EffectSpec::ScheduleEffect {
                unless_paid: None,
                boundary,
                effect: crate::ScheduledPayload::Resolve(effect),
            },
        ] if spec.targets.is_empty() && spec.duration.is_none() => (
            *boundary,
            ScheduledAction::Effect(effect.as_ref().clone()),
            schedule_linked_program(*boundary, spec.kind),
        ),
        [
            EffectSpec::ScheduleEffect {
                boundary,
                unless_paid: Some((EffectRecipient::TriggerEventPlayer, cost)),
                effect: crate::ScheduledPayload::Resolve(effect),
            },
        ] if spec.targets.is_empty() && spec.duration.is_none() => (
            *boundary,
            ScheduledAction::Effect(effect.as_ref().clone()),
            crate::compiler_schedule_cancellable::linked_program(*boundary, *cost),
        ),
        _ => return None,
    };
    let plan = ScheduledPlan::new(primary, DelayedTiming::Boundary(boundary), action);
    Some(match followup {
        Some(followup) => plan.with_followup(followup),
        None => plan,
    })
}

fn append_capture_free_schedule(
    primary: &mut Program,
    boundary_value: ScheduleBoundaryKind,
) -> Option<()> {
    let Some(Operation::Return) = primary.operations.pop() else {
        return None;
    };
    let mut registers = crate::compiler_object_set::RegisterAllocator::after(Register::new(
        maximum_register_index(primary),
        ValueType::Unit,
    ));
    let ability = if let Some(ability) = primary
        .parameters
        .iter()
        .find(|register| register.value_type == ValueType::Ability)
        .copied()
    {
        ability
    } else {
        let ability = registers.next(ValueType::Ability);
        primary.parameters.push(ability);
        ability
    };
    let boundary = registers.next(ValueType::ScheduleBoundary);
    primary
        .required_capabilities
        .insert(Capability::CoreAction(ActionKind::ScheduleProgram));
    primary.operations.extend([
        Operation::ConstScheduleBoundary {
            out: boundary,
            value: boundary_value,
        },
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            inputs: vec![ability, boundary],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Some(())
}

fn source_amount_schedule(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    let (delayed, immediate) = spec.effects.split_last()?;
    let (Recipient::Source, boundary, action) = captured_object_schedule(delayed)? else {
        return None;
    };
    Some(ScheduledPlan::new(
        target_effects_and_scheduled_source(immediate, boundary)?,
        DelayedTiming::Boundary(boundary),
        action,
    ))
}

fn captured_schedule(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    if let [EffectSpec::CreateDelayedDestroy] = spec.effects.as_slice() {
        return Some(ScheduledPlan::new(
            delayed_destroy_program(),
            DelayedTiming::Boundary(ScheduleBoundaryKind::any(
                vizier_rules::ScheduleStep::EndOfCombat,
            )),
            ScheduledAction::DestroyTarget { condition: None },
        ));
    }
    if spec.kind == AbilityKind::Triggered
        && spec.targets.is_empty()
        && spec.duration.is_none()
        && let [effect] = spec.effects.as_slice()
        && let Some((Recipient::Source, boundary, action)) = captured_object_schedule(effect)
    {
        return Some(ScheduledPlan::new(
            resolution::lower_boundary_only(Recipient::Source, boundary)?,
            DelayedTiming::Boundary(boundary),
            action,
        ));
    }
    let duration = spec.duration.clone()?;
    let paired_binding = (spec.effects.len() >= 2).then(|| {
        let split = spec.effects.len().checked_sub(2)?;
        let (immediate, delayed) = spec.effects.split_at(split);
        let [first, second] = delayed else {
            return None;
        };
        Some((immediate, delayed_pair_binding(first, second)?))
    });
    let (immediate, recipient, registration, linked) =
        if let Some((immediate, (recipient, registration, linked))) = paired_binding.flatten() {
            (immediate, recipient, registration, linked)
        } else {
            let (delayed, immediate) = spec.effects.split_last()?;
            let (delayed, threshold) = registration_condition(delayed, spec)?;
            let (recipient, registration, linked) = delayed_binding(delayed, threshold)?;
            (immediate, recipient, registration, linked)
        };
    let target = matches!(recipient, Recipient::Target);
    if (target
        && !matches!(spec.targets.as_slice(), [target]
        if target.minimum == 1 && target.maximum == 1))
        || (!target && !spec.targets.is_empty())
    {
        return None;
    }
    let capture = CaptureSpec {
        tag: if matches!(
            registration,
            Registration::ZoneChange
                | Registration::ZoneChangeSubjectPayload
                | Registration::ZoneChangePair
        ) {
            DELAYED_TARGET_CAPTURE
        } else {
            super::SCHEDULED_OBJECT_CAPTURE
        },
        kind: if target {
            CaptureKind::LockedTarget
        } else {
            CaptureKind::SourceAtCreation
        },
        value_type: if target {
            ValueType::Target
        } else {
            ValueType::Object
        },
    };
    let (immediate, continuous_programs) =
        immediate_effects(immediate, recipient, capture, &duration, registration)?;
    Some(ScheduledPlan {
        primary: resolution::lower(recipient, immediate, registration, duration_kind(duration))?,
        linked,
        continuous_programs,
    })
}

fn registration_condition<'a>(
    effect: &'a EffectSpec,
    spec: &AbilitySpec,
) -> Option<(&'a EffectSpec, Option<u32>)> {
    match effect {
        EffectSpec::Conditional {
            condition: EffectCondition::AbilityActivationsThisTurnAtLeast(threshold),
            effect,
            otherwise: None,
        } if *threshold > 0
            && spec.activation.as_ref().is_some_and(|activation| {
                activation.tracking == crate::ActivationTracking::ThisAbilityThisTurn
            }) =>
        {
            Some((effect, Some(*threshold)))
        }
        EffectSpec::Conditional { .. } => None,
        _ => Some((effect, None)),
    }
}

fn captured_object_schedule(
    schedule: &EffectSpec,
) -> Option<(Recipient, ScheduleBoundaryKind, ScheduledAction)> {
    use EffectRecipient::{Source, Target};
    use ScheduledObjectAction::{
        Destroy, Move, SacrificeByAbilityController, SacrificeByObjectController,
    };

    let EffectSpec::ScheduleEffect {
        boundary,
        unless_paid: None,
        effect: ScheduledPayload::CapturedObject { subject, action },
    } = schedule
    else {
        return None;
    };
    let (recipient, action) = match (subject, action) {
        (Source, Destroy { condition: None }) => {
            (Recipient::Source, ScheduledAction::DestroySource)
        }
        (Source, SacrificeByObjectController) => {
            (Recipient::Source, ScheduledAction::SacrificeSource)
        }
        (Source, SacrificeByAbilityController) => (
            Recipient::Source,
            ScheduledAction::SacrificeControlledObject,
        ),
        (Source, Move(ZoneMoveDestination::OwnerHand)) => (
            Recipient::Source,
            ScheduledAction::MoveSource(ZoneMoveDestination::OwnerHand),
        ),
        (Target, Destroy { condition })
            if matches!(
                condition,
                None | Some(
                    EffectCondition::ObjectAttackedThisTurn
                        | EffectCondition::ObjectDidNotAttackThisTurn
                )
            ) =>
        {
            (
                Recipient::Target,
                ScheduledAction::DestroyTarget {
                    condition: condition.clone(),
                },
            )
        }
        (Target, SacrificeByObjectController) => {
            (Recipient::Target, ScheduledAction::SacrificeTarget)
        }
        (Target, SacrificeByAbilityController) => (
            Recipient::Target,
            ScheduledAction::SacrificeControlledObject,
        ),
        _ => return None,
    };
    Some((recipient, *boundary, action))
}

fn delayed_binding(
    effect: &EffectSpec,
    activation_threshold: Option<u32>,
) -> Option<(Recipient, Registration, ScheduledLink)> {
    let (recipient, boundary, action) = match effect {
        EffectSpec::ScheduleEffect {
            effect: ScheduledPayload::CapturedObject { .. },
            ..
        } => captured_object_schedule(effect)?,
        EffectSpec::ScheduleEffect {
            unless_paid: None,
            boundary,
            effect: crate::ScheduledPayload::Resolve(effect),
        } if crate::compiler_activated_random_sacrifice::is_random_target_sacrifice(effect) => (
            Recipient::Target,
            *boundary,
            ScheduledAction::RandomTargetSacrifice,
        ),
        EffectSpec::CreateDelayedZoneChangeTrigger {
            event: crate::DelayedObjectEvent::ZoneChangeOrUntap { from_zone, to_zone },
            subject: EffectRecipient::Source,
            effect,
        } if activation_threshold.is_none()
            && matches!(
                effect.as_ref(),
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Target,
                    regeneration_allowed: false,
                }
            ) =>
        {
            return Some((
                Recipient::Target,
                Registration::SourceRelease,
                ScheduledLink {
                    timing: DelayedTiming::SourceRelease {
                        from_zone: *from_zone,
                        to_zone: *to_zone,
                    },
                    action: ScheduledAction::DestroyTargetNoRegeneration,
                    followup: None,
                },
            ));
        }
        EffectSpec::CreateDelayedZoneChangeTrigger {
            event: crate::DelayedObjectEvent::ZoneChange { from_zone, to_zone },
            subject: EffectRecipient::Source,
            effect,
        } if activation_threshold.is_none()
            && matches!(
                effect.as_ref(),
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Target,
                    regeneration_allowed: false,
                }
            ) =>
        {
            return Some((
                Recipient::Target,
                Registration::SourceRelease,
                ScheduledLink {
                    timing: DelayedTiming::ZoneChange {
                        from_zone: *from_zone,
                        to_zone: *to_zone,
                    },
                    action: ScheduledAction::DestroyTargetNoRegeneration,
                    followup: None,
                },
            ));
        }
        EffectSpec::CreateDelayedZoneChangeTrigger {
            event: crate::DelayedObjectEvent::ZoneChange { from_zone, to_zone },
            subject: EffectRecipient::Target,
            effect,
        } if activation_threshold.is_none() => {
            let action = match effect.as_ref() {
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Source,
                    regeneration_allowed: true,
                } => ScheduledAction::DestroySource,
                EffectSpec::SacrificeBoundObject => ScheduledAction::SacrificeSource,
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Target,
                    regeneration_allowed: false,
                } => ScheduledAction::DestroyTargetNoRegeneration,
                EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(
                    crate::TargetMoveSpec {
                        destination:
                            destination @ ZoneMoveDestination::SharedRegion {
                                region: vizier_rules::RegionKind::Exile,
                                placement: crate::ZoneMovePlacement::Top,
                            },
                        granted: None,
                        optional: false,
                        exile_on_departure: false,
                    },
                )) => ScheduledAction::MoveCapturedObject(*destination),
                _ => return None,
            };
            let registration = match action {
                ScheduledAction::DestroyTargetNoRegeneration => Registration::SourceRelease,
                ScheduledAction::MoveCapturedObject(_) => Registration::ZoneChangeSubjectPayload,
                _ => Registration::ZoneChange,
            };
            let timing = if matches!(action, ScheduledAction::DestroyTargetNoRegeneration) {
                DelayedTiming::SourceRelease {
                    from_zone: *from_zone,
                    to_zone: *to_zone,
                }
            } else {
                DelayedTiming::ZoneChange {
                    from_zone: *from_zone,
                    to_zone: *to_zone,
                }
            };
            return Some((
                Recipient::Target,
                registration,
                ScheduledLink {
                    timing,
                    action,
                    followup: None,
                },
            ));
        }
        EffectSpec::CreateDelayedZoneChangeTrigger {
            event: crate::DelayedObjectEvent::ControllerChange,
            subject: EffectRecipient::Target,
            effect,
        } if activation_threshold.is_none() => {
            return Some((
                Recipient::Target,
                Registration::ControllerChange,
                ScheduledLink {
                    timing: DelayedTiming::ControllerChange,
                    action: ScheduledAction::Effect(effect.as_ref().clone()),
                    followup: None,
                },
            ));
        }
        _ => return None,
    };
    Some((
        recipient,
        Registration::Boundary {
            boundary,
            activation_threshold,
        },
        ScheduledLink {
            timing: DelayedTiming::Boundary(boundary),
            action,
            followup: None,
        },
    ))
}

fn delayed_pair_binding(
    first: &EffectSpec,
    second: &EffectSpec,
) -> Option<(Recipient, Registration, ScheduledLink)> {
    if let Some(binding) = delayed_destroy_pair_binding(first, second) {
        return Some(binding);
    }
    let (first_from, first_to, first_subject) = delayed_sacrifice_parts(first)?;
    let (second_from, second_to, second_subject) = delayed_sacrifice_parts(second)?;
    (first_from == second_from && first_to == second_to).then_some(())?;
    (matches!(first_subject, EffectRecipient::Target)
        && matches!(second_subject, EffectRecipient::Source)
        || matches!(first_subject, EffectRecipient::Source)
            && matches!(second_subject, EffectRecipient::Target))
    .then_some(())?;
    Some((
        Recipient::Target,
        Registration::ZoneChangePair,
        ScheduledLink {
            timing: DelayedTiming::ZoneChange {
                from_zone: first_from,
                to_zone: first_to,
            },
            action: ScheduledAction::SacrificeSourceAndTarget,
            followup: None,
        },
    ))
}

include!("compiler_schedule_plan_destroy_pair.rs");

fn delayed_sacrifice_parts(
    effect: &EffectSpec,
) -> Option<(AbilityZone, AbilityZone, EffectRecipient)> {
    let EffectSpec::CreateDelayedZoneChangeTrigger {
        event: crate::DelayedObjectEvent::ZoneChange { from_zone, to_zone },
        subject,
        effect,
    } = effect
    else {
        return None;
    };
    matches!(effect.as_ref(), EffectSpec::SacrificeBoundObject)
        .then_some((*from_zone, *to_zone, *subject))
}

fn immediate_effects(
    effects: &[EffectSpec],
    recipient: Recipient,
    capture: CaptureSpec,
    duration: &EffectDuration,
    registration: Registration,
) -> Option<(Immediate, Vec<Program>)> {
    let recipient = match recipient {
        Recipient::Source => EffectRecipient::Source,
        Recipient::Target => EffectRecipient::Target,
    };
    if let [
        crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
            choices,
            recipient: crate::ResourceRecipient::ActivatingPlayer,
            stored_kind: None,
            dynamic_count: None,
            validation: false,
        }),
    ] = effects
        && let Some((colors, amount)) = crate::ability_spec::uniform_mana_outputs(choices)
        && let [color] = colors.as_slice()
    {
        return Some((
            Immediate::Mana {
                color: *color,
                amount,
            },
            Vec::new(),
        ));
    }
    if let [
        EffectSpec::CantBeRegeneratedUntilEndOfTurn,
        EffectSpec::CreateRuleEffect {
            rule,
            duration: rule_duration,
            recipient: subject,
        },
    ] = effects
        && *subject == recipient
        && rule_duration == duration
        && *duration == EffectDuration::UntilEndOfTurn
    {
        return Some((
            Immediate::ContinuousAndRule { rule: *rule },
            vec![regeneration_prohibition_contribution(capture)],
        ));
    }
    if let [
        EffectSpec::Pump {
            power: NumberExpr::Constant(power),
            toughness: NumberExpr::Constant(toughness),
            recipient: subject,
        },
        EffectSpec::CreateRuleEffect {
            rule: first_rule,
            duration: first_duration,
            recipient: first_subject,
        },
        EffectSpec::CreateRuleEffect {
            rule: second_rule,
            duration: second_duration,
            recipient: second_subject,
        },
    ] = effects
        && *subject == recipient
        && *first_subject == recipient
        && *second_subject == recipient
        && first_duration == duration
        && second_duration == duration
        && *duration == EffectDuration::UntilEndOfTurn
    {
        return Some((
            Immediate::ContinuousAndRules {
                rules: [*first_rule, *second_rule],
            },
            vec![constant_power_toughness_contribution_for_capture(
                *power, *toughness, capture,
            )],
        ));
    }
    if let [
        EffectSpec::SetTapped {
            tapped,
            recipient: subject,
        },
        EffectSpec::SetController {
            recipient: controller_recipient,
            controller: crate::EffectPlayer::AbilityController,
        },
        EffectSpec::GrantKeyword {
            keyword,
            recipient: keyword_recipient,
        },
    ] = effects
        && *subject == recipient
        && *controller_recipient == recipient
        && *keyword_recipient == recipient
        && !*tapped
        && *duration == EffectDuration::UntilEndOfTurn
        && matches!(registration, Registration::ControllerChange)
    {
        return Some((
            Immediate::SetTappedAndContinuous {
                tapped: *tapped,
                controller_capture: crate::compiler_continuous_effect::CONTROLLER_CAPTURE,
            },
            vec![
                crate::compiler_continuous_effect::captured_controller_contribution_at_capture(
                    capture,
                    crate::compiler_continuous_effect::CONTROLLER_CAPTURE,
                ),
                constant_keyword_contribution_for_capture(*keyword, capture),
            ],
        ));
    }
    if let [
        EffectSpec::CreateRuleEffect {
            rule,
            duration: rule_duration,
            recipient: subject,
        },
    ] = effects
        && *subject == recipient
        && rule_duration == duration
    {
        return Some((Immediate::Rule(*rule), Vec::new()));
    }
    if effects
        == [EffectSpec::CantBeBlockedUntilEndOfTurn {
            recipient: crate::EffectRecipient::Target,
        }]
        && recipient == EffectRecipient::Target
        && *duration == EffectDuration::UntilEndOfTurn
    {
        return Some((
            Immediate::Continuous {
                capture_target_power: false,
                controller_capture: None,
            },
            vec![crate::compiler_continuous_effect::captured_unblockable_contribution()],
        ));
    }
    if effects.is_empty() || effects.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return None;
    }
    if matches!(registration, Registration::SourceRelease)
        && effects
            == [EffectSpec::SetController {
                recipient: EffectRecipient::Target,
                controller: crate::EffectPlayer::AbilityController,
            }]
    {
        return Some((
            Immediate::Continuous {
                capture_target_power: false,
                controller_capture: Some(SOURCE_RELEASE_CONTROLLER_CAPTURE),
            },
            vec![captured_controller_contribution_at_capture(
                capture,
                SOURCE_RELEASE_CONTROLLER_CAPTURE,
            )],
        ));
    }
    let mut contributions = Vec::new();
    let mut capture_target_power = false;
    let mut has_stat_modifier = false;
    for effect in effects {
        let contribution = match effect {
            EffectSpec::Pump {
                power: NumberExpr::Constant(power),
                toughness: NumberExpr::Constant(toughness),
                recipient: subject,
            } if *subject == recipient && !has_stat_modifier => {
                has_stat_modifier = true;
                constant_power_toughness_contribution_for_capture(*power, *toughness, capture)
            }
            EffectSpec::PumpPowerByTargetPower {
                recipient: EffectRecipient::Target,
            } if recipient == EffectRecipient::Target && !has_stat_modifier => {
                has_stat_modifier = true;
                capture_target_power = true;
                captured_power_toughness_contribution_at_capture(capture)
            }
            EffectSpec::GrantKeyword {
                keyword,
                recipient: subject,
            } if *subject == recipient => {
                constant_keyword_contribution_for_capture(*keyword, capture)
            }
            _ => return None,
        };
        contributions.push(contribution);
    }
    Some((
        Immediate::Continuous {
            capture_target_power,
            controller_capture: None,
        },
        contributions,
    ))
}

include!("compiler_schedule_plan/continuous_restriction.rs");
