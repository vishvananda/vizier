use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, IR_VERSION, Operation,
    Program, ProgramKind, QueryKind, Register, Ruleset, ScheduleBoundaryKind, ValueType,
};

use crate::{
    AbilityAst, AbilityKind, AbilityLink, AbilityLinkRole, AbilitySpec, AbilityZone,
    CompiledAbility, CounterChangeAmount, EffectCondition, EffectDuration, EffectRecipient,
    EffectSpec, ObjectSetSelector, PermanentType, SourceTapCondition, TargetChooser, TargetSpec,
    TargetSpecPredicate, TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerStep,
    TriggerSubject, ZoneMoveDestination, ZoneMovePlacement,
};

pub(crate) const SCHEDULED_OBJECT_CAPTURE: u16 = 0;
pub(crate) const DELAYED_TARGET_CAPTURE: u16 = 1;
#[path = "compiler_schedule_linked_program.rs"]
mod linked_program;
use linked_program::linked_program;
#[path = "compiler_schedule_move.rs"]
mod move_program;
#[path = "compiler_schedule_object_set.rs"]
mod object_set;
#[path = "compiler_schedule_spell_cast.rs"]
mod spell_cast;
use object_set::linked_object_set_destroy_program;
pub(super) use object_set::{
    end_step_object_set_destroy_program, observed_attack_group_destroy_program,
    registered_turn_object_set_destroy_program,
};
#[path = "compiler_schedule_rules.rs"]
mod schedule_rules;
pub(crate) use schedule_rules::scheduled_rule_program;

pub(super) fn cleanup_sacrifice_link() -> ScheduledLink {
    ScheduledLink {
        timing: DelayedTiming::Boundary(ScheduleBoundaryKind::any(
            vizier_rules::ScheduleStep::Cleanup,
        )),
        action: ScheduledAction::SacrificeSource,
        followup: None,
    }
}

pub(super) fn combat_block_rule_schedule(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    schedule_rules::combat_block_rule_schedule(spec)
}
const LINKED_ORDINAL_BASE: u32 = u32::MAX / 2;
const LINKED_SYNTAX: &str = "internal.scheduled_resolution";

/// The second and later schedules on a printed line use synthetic
/// groups counted down from `u32::MAX`. Reserve their own ordinal range.
pub(crate) fn linked_ordinal(group: u32) -> u32 {
    LINKED_ORDINAL_BASE
        .checked_sub(group)
        .or_else(|| (LINKED_ORDINAL_BASE / 2).checked_add(u32::MAX - group))
        .expect("linked ability ordinal")
}

/// Mirror the linked ability's ordinal in the upper half. A second
/// schedule on one line has a synthetic group counted down from `u32::MAX`.
pub(crate) fn followup_ordinal(group: u32) -> u32 {
    (u32::MAX - linked_ordinal(group))
        .checked_add(1)
        .expect("bounded follow-up ordinal")
}

#[cfg(test)]
#[test]
fn followup_ordinals_distinguish_schedules_on_the_same_line() {
    let groups = [0, 1, u32::MAX, u32::MAX - 1];
    let ordinals = groups.map(followup_ordinal);
    assert_eq!(ordinals[1], LINKED_ORDINAL_BASE + 3);
    assert!(
        ordinals
            .iter()
            .all(|ordinal| *ordinal > LINKED_ORDINAL_BASE)
    );
    assert_eq!(
        std::collections::BTreeSet::from(ordinals).len(),
        groups.len()
    );
}

#[derive(Debug, Clone)]
pub(super) enum ScheduledAction {
    DestroyTarget {
        condition: Option<EffectCondition>,
    },
    DestroyTargetNoRegeneration,
    DestroyObjectSet {
        selector: ObjectSetSelector,
        conditions: Vec<EffectCondition>,
        regeneration_allowed: bool,
    },
    DestroyRelatedObjectSet {
        selector: crate::RelatedObjectSetSelector,
        regeneration_allowed: bool,
    },
    SacrificeCapturedObjectSet,
    SacrificeSource,
    SacrificeTarget,
    SacrificeControlledObject,
    SacrificeSourceAndTarget,
    RandomTargetSacrifice,
    DestroySourceAndTarget,
    DestroySource,
    MoveSource(ZoneMoveDestination),
    MoveCapturedObject(ZoneMoveDestination),
    MoveCapturedExileSuccessorToHand,
    ReturnGraveyardSuccessorToBattlefield,
    MoveLockedObject(ZoneMoveDestination),
    MoveCapturedObjectSet(ZoneMoveDestination),
    ReturnCapturedExileSetToControllerBattlefield,
    PreventionCounter {
        counter: crate::CounterKind,
        per: i64,
    },
    Effect(EffectSpec),
    Effects(Vec<EffectSpec>),
    DestroyTargetAndArmCounter,
}

#[derive(Debug, Clone)]
pub(super) struct ScheduledLink {
    timing: DelayedTiming,
    action: ScheduledAction,
    /// A further delayed ability this payload arms while it resolves.
    followup: Option<ScheduledFollowup>,
}

/// Delayed ability a scheduled payload arms against the object it just moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScheduledFollowup {
    SacrificeOnSourceControlLoss,
    CounterSourceAtNextEndStep,
}

#[derive(Debug, Clone)]
pub(crate) enum DelayedTiming {
    Boundary(ScheduleBoundaryKind),
    CombatBlock,
    Damage,
    ZoneChange {
        from_zone: AbilityZone,
        to_zone: AbilityZone,
    },
    SourceRelease {
        from_zone: AbilityZone,
        to_zone: AbilityZone,
    },
    ControllerChange,
    AttackerUnblocked,
    TargetAttackerUnblocked,
    SpellCast {
        controller_scope: TriggerControllerScope,
        object_filter: Box<crate::TargetSpecPredicate>,
    },
}

#[path = "compiler_schedule_combat_sacrifice.rs"]
pub(crate) mod combat_sacrifice;
#[path = "compiler_schedule_counter_followup.rs"]
mod counter_followup;
pub(crate) use counter_followup::program as counter_followup_program;
#[path = "compiler_schedule_first_strike.rs"]
mod first_strike;
#[path = "compiler_schedule_free_payload.rs"]
mod free_payload;
use free_payload::capture_free_payload;
#[path = "compiler_schedule_plan.rs"]
pub(crate) mod plan;
#[path = "compiler_schedule_resolution.rs"]
pub(crate) mod resolution;
pub(crate) use resolution::lower_delayed_spell_cast;
#[path = "compiler_schedule_token_lifecycle.rs"]
mod token_lifecycle;
pub(super) use first_strike::first_strike_payment_program;
pub(super) use plan::{ScheduledPlan, analyze, analyze_checked};

include!("compiler_schedule_ice.rs");

pub(super) fn delayed_destroy_program() -> Program {
    scheduled_destroy_program(ScheduleBoundaryKind::any(
        vizier_rules::ScheduleStep::EndOfCombat,
    ))
}

pub(super) fn lower_effects(spec: &AbilitySpec) -> Option<Program> {
    analyze(spec).map(|plan| plan.primary)
}

pub(super) fn scheduled_destroy_program(boundary_value: ScheduleBoundaryKind) -> Program {
    let subject = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let boundary = Register::new(2, ValueType::ScheduleBoundary);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject, ability],
        captures: vec![CaptureSpec {
            tag: SCHEDULED_OBJECT_CAPTURE,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::ScheduleProgram,
        )]),
        operations: vec![
            Operation::Capture {
                capture_tag: SCHEDULED_OBJECT_CAPTURE,
                value: subject,
            },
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
        ],
    }
}

pub(super) fn linked_scheduled_action(
    face: usize,
    ability: usize,
    ast: &AbilityAst,
    source: String,
    mechanic: &str,
    scheduled: &ScheduledLink,
    ruleset: &Ruleset,
) -> Result<CompiledAbility, String> {
    let cascade = matches!(
        &scheduled.action,
        ScheduledAction::Effect(EffectSpec::Cascade)
    );
    let cascade_ast = cascade.then(|| crate::compiler_cascade::cascade().0);
    let spec = cascade_ast
        .as_ref()
        .map_or_else(|| linked_spec(scheduled), AbilitySpec::from_ast);
    let program = linked_program(scheduled)
        .ok_or("unsupported delayed payload or unavailable scheduled binding")?;
    let ruleset =
        crate::compiler::cardpack_ruleset(ruleset, &program).map_err(|error| error.to_string())?;
    let verification = ruleset
        .verify(&program)
        .map_err(|error| error.to_string())?;
    Ok(CompiledAbility {
        face_index: u32::try_from(face).expect("source face index fits u32"),
        ordinal: linked_ordinal(u32::try_from(ability).expect("source ability index fits u32")),
        intrinsic: false,
        class_level: None,
        solved: false,
        level_range: None,
        source,
        syntax_origin: None,
        x_not_zero: false,
        chosen_cost_objects: None,
        context_syntax: Vec::new(),
        syntax_form: LINKED_SYNTAX.to_owned(),
        mechanic_id: if cascade { "casting.cascade" } else { mechanic }.to_owned(),
        link: Some(AbilityLink {
            group: u32::try_from(ability).expect("source ability index fits u32"),
            role: AbilityLinkRole::Pair,
        }),
        ast: cascade_ast.unwrap_or_else(|| ast.clone()),
        spec,
        program,
        condition_program: None,
        activation_cost_adjustment: None,
        activation_mana_colors_among: None,
        static_value: None,
        payment_preparation_program: None,
        payment_alternate_program: None,
        event_body: None,
        continuous_programs: Vec::new(),
        verification,
        modes: Vec::new(),
        display: None,
        tokens: Vec::new(),
        keywords: Vec::new(),
        trigger_captures: None,
        payment_capture: None,
        entry_subtype: None,
        trigger_optional: false,
        resolves_with_illegal_targets: false,
        uses_attached_object: false,
        resolution_number_choice: None,
        resolution_subgame: None,
        static_selector: None,
        static_condition: None,
        named_conjure: Vec::new(),
        rampage: false,
    })
}

/// Compiles the delayed ability a scheduled payload arms while it resolves.
///
/// The payload already occupies its group's paired slot, so the armed ability
/// joins the same group under [`vizier_content_magic::DELAYED_FOLLOWUP_LINK_ROLE`].
pub(super) fn delayed_followup_action(
    face: usize,
    ability: usize,
    source: String,
    scheduled: &ScheduledLink,
    ruleset: &Ruleset,
) -> Option<Result<CompiledAbility, String>> {
    match scheduled.followup? {
        ScheduledFollowup::SacrificeOnSourceControlLoss => Some(control_loss_sacrifice_ability(
            face,
            ability,
            source,
            vizier_content_magic::DELAYED_FOLLOWUP_LINK_ROLE,
            ruleset,
        )),
        ScheduledFollowup::CounterSourceAtNextEndStep => Some(counter_followup::ability(
            face,
            ability,
            source,
            vizier_content_magic::DELAYED_FOLLOWUP_LINK_ROLE,
            ruleset,
        )),
    }
}

/// The delayed "sacrifice it when you lose control of this permanent" ability
/// that a returned card's mover arms. A scheduled payload already fills its
/// group's pair, so it names this ability by the follow-up role; a printed
/// ability that returns a group from death history takes it as its pair.
pub(super) fn control_loss_sacrifice_ability(
    face: usize,
    ability: usize,
    source: String,
    role: AbilityLinkRole,
    ruleset: &Ruleset,
) -> Result<CompiledAbility, String> {
    let program = if role == AbilityLinkRole::Pair {
        vizier_content_magic::damage_history_return::sacrifice_program()
    } else {
        control_loss_sacrifice_program()
    };
    let spec = control_loss_sacrifice_spec();
    let verification = ruleset
        .verify(&program)
        .map_err(|error| error.to_string())?;
    Ok(CompiledAbility {
        face_index: u32::try_from(face).expect("source face index fits u32"),
        ordinal: LINKED_ORDINAL_BASE
            .checked_add(1)
            .and_then(|base| {
                base.checked_add(u32::try_from(ability).expect("source ability index fits u32"))
            })
            .expect("delayed follow-up ability ordinal"),
        intrinsic: false,
        class_level: None,
        solved: false,
        level_range: None,
        source,
        syntax_origin: None,
        x_not_zero: false,
        chosen_cost_objects: None,
        context_syntax: Vec::new(),
        syntax_form: LINKED_SYNTAX.to_owned(),
        mechanic_id: CONTROL_LOSS_SACRIFICE_MECHANIC.to_owned(),
        link: Some(AbilityLink {
            group: u32::try_from(ability).expect("source ability index fits u32"),
            role,
        }),
        ast: crate::ability_spec::trigger_ast(
            control_loss_trigger_spec(),
            vec![EffectSpec::LinkedObjectControlLossSacrifice],
        ),
        spec,
        program,
        condition_program: None,
        activation_cost_adjustment: None,
        activation_mana_colors_among: None,
        static_value: None,
        payment_preparation_program: None,
        payment_alternate_program: None,
        event_body: None,
        continuous_programs: Vec::new(),
        verification,
        modes: Vec::new(),
        display: None,
        tokens: Vec::new(),
        keywords: Vec::new(),
        trigger_captures: None,
        payment_capture: None,
        entry_subtype: None,
        trigger_optional: false,
        resolves_with_illegal_targets: false,
        uses_attached_object: false,
        resolution_number_choice: None,
        resolution_subgame: None,
        static_selector: None,
        static_condition: None,
        named_conjure: Vec::new(),
        rampage: false,
    })
}

pub(super) const CONTROL_LOSS_SACRIFICE_MECHANIC: &str =
    "zone.linked_object_control_loss_sacrifice";

fn control_loss_trigger_spec() -> TriggerSpec {
    TriggerSpec {
        event: TriggerEventKind::ControllerChanged,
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
        subject: TriggerSubject::Source,
        resolution_payment: None,
        resolution_sacrifice: None,
    }
}

fn control_loss_sacrifice_spec() -> AbilitySpec {
    AbilitySpec {
        kind: AbilityKind::Triggered,
        active_zones: vec![AbilityZone::Battlefield],
        activation: None,
        additional_costs: Vec::new(),
        target_count_cost_increase: None,
        variable_mana_requirement: None,
        variable_mana_life_gain_bound: None,
        variable_maximum: None,
        variable_definition: None,
        targets: Vec::new(),
        mode_choice: None,
        trigger: Some(control_loss_trigger_spec()),
        resolution_payment: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
        resolution_objects: Vec::new(),
        resolution_mana_spend_restrictions: Vec::new(),
        effects: vec![EffectSpec::LinkedObjectControlLossSacrifice],
        duration: None,
    }
}

fn active_player_object_set_link(spec: &AbilitySpec) -> Option<ScheduledLink> {
    if spec.kind != AbilityKind::Spell
        || spec.activation.is_some()
        || spec.trigger.is_some()
        || !spec.targets.is_empty()
        || spec.mode_choice.is_some()
        || !spec.additional_costs.is_empty()
        || spec.target_count_cost_increase.is_some()
        || spec.variable_mana_requirement.is_some()
        || spec.variable_maximum.is_some()
        || spec.resolution_payment.is_some()
        || spec.resolution_sacrifice.is_some()
        || spec.resolution_object_choice.is_some()
        || !spec.resolution_objects.is_empty()
        || !spec.resolution_mana_spend_restrictions.is_empty()
    {
        return None;
    }
    let (scheduled, immediate) = spec.effects.split_last()?;
    match immediate {
        [] if spec.duration.is_none() => {}
        [
            EffectSpec::CreateRuleEffect {
                rule: vizier_rules::CapturedRuleKind::AttackIfAble,
                duration,
                recipient: EffectRecipient::ActivePlayer,
            },
        ] if spec.duration.as_ref() == Some(duration)
            && matches!(
                duration,
                EffectDuration::UntilEndOfTurn
                    | EffectDuration::UntilEndOfCombat
                    | EffectDuration::UntilNextStep {
                        player: vizier_rules::DurationPlayer::EffectController,
                        step: vizier_rules::DurationStep::Upkeep,
                    }
            ) => {}
        _ => return None,
    }
    let EffectSpec::DestroyObjectSet {
        method: crate::ObjectSetDestruction::Scheduled(boundary),
        selector,
        conditions,
        regeneration_allowed,
    } = scheduled
    else {
        return None;
    };
    if selector.region != vizier_rules::RegionKind::Battlefield {
        return None;
    }
    let action = ScheduledAction::DestroyObjectSet {
        selector: selector.clone(),
        conditions: conditions.clone(),
        regeneration_allowed: *regeneration_allowed,
    };
    let link = ScheduledLink {
        timing: DelayedTiming::Boundary(*boundary),
        action,
        followup: None,
    };
    linked_program(&link)?;
    Some(link)
}

fn active_player_scheduled_object_set_program(
    spec: &AbilitySpec,
    scheduled: &ScheduledLink,
) -> Option<Program> {
    let ability = Register::new(0, ValueType::Ability);
    let active_player = Register::new(1, ValueType::Player);
    let target = Register::new(2, ValueType::Target);
    let duration = Register::new(3, ValueType::Duration);
    let boundary = Register::new(4, ValueType::ScheduleBoundary);
    let mut required_capabilities = BTreeSet::from([
        Capability::StateQuery,
        Capability::CoreAction(ActionKind::ScheduleProgram),
    ]);
    if spec.effects.iter().any(|effect| {
        matches!(
            effect,
            EffectSpec::CreateRuleEffect {
                rule: vizier_rules::CapturedRuleKind::AttackIfAble,
                ..
            }
        )
    }) {
        required_capabilities.insert(Capability::CoreAction(ActionKind::CreateRuleEffect));
    }
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: vec![CaptureSpec {
            tag: SCHEDULED_OBJECT_CAPTURE,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        }],
        required_capabilities,
        operations: {
            let mut operations = vec![
                Operation::Query {
                    out: active_player,
                    kind: QueryKind::ActivePlayer,
                    inputs: Vec::new(),
                },
                Operation::AsTarget {
                    out: target,
                    input: active_player,
                },
                Operation::Capture {
                    capture_tag: SCHEDULED_OBJECT_CAPTURE,
                    value: target,
                },
            ];
            for effect in &spec.effects {
                match effect {
                    EffectSpec::CreateRuleEffect {
                        rule,
                        duration: effect_duration,
                        ..
                    } => operations.extend(
                        crate::compiler_rule_effect::lower(
                            *rule,
                            target,
                            duration,
                            Register::new(5, ValueType::CapturedRule),
                            crate::compiler_continuous_effect::duration_kind(
                                effect_duration.clone(),
                            ),
                        )?
                        .operations,
                    ),
                    EffectSpec::DestroyObjectSet {
                        method: crate::ObjectSetDestruction::Scheduled(_),
                        ..
                    } => operations.extend([
                        Operation::ConstScheduleBoundary {
                            out: boundary,
                            value: match scheduled.timing {
                                DelayedTiming::Boundary(boundary) => boundary,
                                DelayedTiming::ZoneChange { .. }
                                | DelayedTiming::SourceRelease { .. }
                                | DelayedTiming::ControllerChange
                                | DelayedTiming::AttackerUnblocked
                                | DelayedTiming::TargetAttackerUnblocked
                                | DelayedTiming::SpellCast { .. }
                                | DelayedTiming::Damage
                                | DelayedTiming::CombatBlock => {
                                    unreachable!("object-set destruction uses a step boundary")
                                }
                            },
                        },
                        Operation::ApplyAction {
                            kind: ActionKind::ScheduleProgram,
                            inputs: vec![ability, boundary],
                            continuation_slot: None,
                            item_bound: 1,
                        },
                    ]),
                    _ => unreachable!("scheduled object-set shape was validated"),
                }
            }
            operations.push(Operation::Return);
            operations
        },
    })
}

fn linked_spec(scheduled: &ScheduledLink) -> AbilitySpec {
    let combat_block_rule = schedule_rules::combat_block_rule_action(scheduled);
    AbilitySpec {
        kind: AbilityKind::Triggered,
        active_zones: vec![AbilityZone::Battlefield],
        activation: None,
        additional_costs: Vec::new(),
        target_count_cost_increase: None,
        variable_mana_requirement: None,
        variable_mana_life_gain_bound: None,
        variable_maximum: None,
        variable_definition: None,
        targets: linked_targets(scheduled),
        mode_choice: None,
        trigger: Some(TriggerSpec {
            event: match scheduled.timing {
                DelayedTiming::Boundary(_) => TriggerEventKind::StepOrPhase,
                DelayedTiming::Damage => TriggerEventKind::Damage,
                DelayedTiming::CombatBlock => TriggerEventKind::BecomesBlocking,
                DelayedTiming::ZoneChange { .. } | DelayedTiming::SourceRelease { .. } => {
                    TriggerEventKind::ZoneChange
                }
                DelayedTiming::ControllerChange => TriggerEventKind::ControllerChanged,
                DelayedTiming::AttackerUnblocked | DelayedTiming::TargetAttackerUnblocked => {
                    TriggerEventKind::AttackerUnblocked
                }
                DelayedTiming::SpellCast { .. } => TriggerEventKind::SpellCast,
            },
            step: match scheduled.timing {
                DelayedTiming::Boundary(boundary) => Some(TriggerStep::from(boundary.step)),
                DelayedTiming::ZoneChange { .. }
                | DelayedTiming::SourceRelease { .. }
                | DelayedTiming::ControllerChange
                | DelayedTiming::AttackerUnblocked
                | DelayedTiming::TargetAttackerUnblocked
                | DelayedTiming::SpellCast { .. }
                | DelayedTiming::Damage
                | DelayedTiming::CombatBlock => None,
            },
            source_tap_condition: SourceTapCondition::Any,
            additional_events: linked_additional_events(scheduled),
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: match scheduled.timing {
                DelayedTiming::ZoneChange { from_zone, .. }
                | DelayedTiming::SourceRelease { from_zone, .. } => Some(from_zone),
                DelayedTiming::Boundary(_)
                | DelayedTiming::ControllerChange
                | DelayedTiming::AttackerUnblocked
                | DelayedTiming::TargetAttackerUnblocked
                | DelayedTiming::SpellCast { .. }
                | DelayedTiming::Damage
                | DelayedTiming::CombatBlock => None,
            },
            to_zone: match scheduled.timing {
                DelayedTiming::ZoneChange { to_zone, .. }
                | DelayedTiming::SourceRelease { to_zone, .. } => Some(to_zone),
                DelayedTiming::Boundary(_)
                | DelayedTiming::ControllerChange
                | DelayedTiming::AttackerUnblocked
                | DelayedTiming::TargetAttackerUnblocked
                | DelayedTiming::SpellCast { .. }
                | DelayedTiming::Damage
                | DelayedTiming::CombatBlock => None,
            },
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: schedule_rules::linked_object_filter(scheduled, combat_block_rule),
            controller_scope: match scheduled.timing {
                DelayedTiming::SpellCast {
                    controller_scope, ..
                } => controller_scope,
                DelayedTiming::Boundary(_)
                | DelayedTiming::Damage
                | DelayedTiming::CombatBlock
                | DelayedTiming::ZoneChange { .. }
                | DelayedTiming::SourceRelease { .. }
                | DelayedTiming::ControllerChange => TriggerControllerScope::Any,
                // The scheduling spell watches "a creature you control".
                DelayedTiming::AttackerUnblocked | DelayedTiming::TargetAttackerUnblocked => {
                    TriggerControllerScope::SourceController
                }
            },
            exclude_source: false,
            subject: match scheduled.timing {
                DelayedTiming::AttackerUnblocked | DelayedTiming::TargetAttackerUnblocked => {
                    TriggerSubject::CombatAttacker
                }
                DelayedTiming::CombatBlock if combat_block_rule => TriggerSubject::CombatBlocker,
                DelayedTiming::Damage | DelayedTiming::CombatBlock => TriggerSubject::Source,
                _ => TriggerSubject::Any,
            },
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        resolution_payment: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
        resolution_objects: Vec::new(),
        resolution_mana_spend_restrictions: Vec::new(),
        effects: match &scheduled.action {
            ScheduledAction::Effects(effects) => effects.clone(),
            _ => vec![match &scheduled.action {
                ScheduledAction::DestroyTarget { condition: None }
                | ScheduledAction::DestroySource
                | ScheduledAction::DestroySourceAndTarget
                | ScheduledAction::DestroyTargetAndArmCounter => EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Target,
                    regeneration_allowed: true,
                },
                ScheduledAction::DestroyTargetNoRegeneration => EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Target,
                    regeneration_allowed: false,
                },
                ScheduledAction::DestroyTarget {
                    condition: Some(condition),
                } => EffectSpec::Conditional {
                    condition: condition.clone(),
                    otherwise: None,
                    effect: Box::new(EffectSpec::DestroyObject {
                        recipient: EffectRecipient::Target,
                        regeneration_allowed: true,
                    }),
                },
                ScheduledAction::DestroyObjectSet {
                    selector,
                    conditions,
                    regeneration_allowed,
                } => EffectSpec::DestroyObjectSet {
                    method: crate::ObjectSetDestruction::Immediate,
                    selector: selector.clone(),
                    conditions: conditions.clone(),
                    regeneration_allowed: *regeneration_allowed,
                },
                ScheduledAction::DestroyRelatedObjectSet {
                    selector,
                    regeneration_allowed,
                } => EffectSpec::DestroyRelatedObjects {
                    selector: selector.clone(),
                    regeneration_allowed: *regeneration_allowed,
                },
                ScheduledAction::SacrificeSource => {
                    EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice
                }
                ScheduledAction::SacrificeTarget
                | ScheduledAction::SacrificeControlledObject
                | ScheduledAction::SacrificeCapturedObjectSet
                | ScheduledAction::SacrificeSourceAndTarget => EffectSpec::SacrificeBoundObject,
                ScheduledAction::RandomTargetSacrifice => {
                    crate::compiler_activated_random_sacrifice::random_target_sacrifice_effect()
                }
                ScheduledAction::MoveSource(destination)
                | ScheduledAction::MoveCapturedObjectSet(destination)
                | ScheduledAction::MoveLockedObject(destination)
                | ScheduledAction::MoveCapturedObject(destination) => {
                    EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget((*destination).into()))
                }
                ScheduledAction::ReturnCapturedExileSetToControllerBattlefield
                | ScheduledAction::ReturnGraveyardSuccessorToBattlefield => {
                    EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(
                        ZoneMoveDestination::SourceControllerBattlefield.into(),
                    ))
                }
                ScheduledAction::MoveCapturedExileSuccessorToHand => EffectSpec::Primitive(
                    crate::EffectPrimitive::MoveTarget(ZoneMoveDestination::OwnerHand.into()),
                ),
                ScheduledAction::PreventionCounter { counter, per } => {
                    EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
                        optional: false,
                        counter: Some(*counter),
                        amount: CounterChangeAmount::PreventedDamage { per: *per },
                        recipient: EffectRecipient::Target,
                    })
                }
                ScheduledAction::Effect(effect) => effect.clone(),
                ScheduledAction::Effects(_) => unreachable!("handled above"),
            }],
        },
        duration: match scheduled.timing {
            DelayedTiming::CombatBlock if combat_block_rule => None,
            DelayedTiming::CombatBlock => Some(EffectDuration::UntilEndOfTurn),
            DelayedTiming::Damage
            | DelayedTiming::Boundary(_)
            | DelayedTiming::ZoneChange { .. }
            | DelayedTiming::SourceRelease { .. }
            | DelayedTiming::ControllerChange
            | DelayedTiming::AttackerUnblocked
            | DelayedTiming::TargetAttackerUnblocked
            | DelayedTiming::SpellCast { .. } => None,
        },
    }
}

fn linked_additional_events(scheduled: &ScheduledLink) -> Vec<TriggerEventKind> {
    match (&scheduled.timing, &scheduled.action) {
        (DelayedTiming::SourceRelease { .. }, _) => vec![TriggerEventKind::BecomesUntapped],
        (
            DelayedTiming::CombatBlock,
            ScheduledAction::Effect(EffectSpec::RelatedObjectsGainKeyword { .. }),
        ) => vec![TriggerEventKind::BecomesBlocked],
        _ => Vec::new(),
    }
}

fn linked_targets(scheduled: &ScheduledLink) -> Vec<TargetSpec> {
    if !matches!(scheduled.timing, DelayedTiming::AttackerUnblocked)
        || matches!(&scheduled.action, ScheduledAction::Effects(effects)
            if crate::compiler_combat_partition::delayed_source_counter(effects).is_some())
    {
        return Vec::new();
    }
    vec![TargetSpec {
        count_binding: crate::TargetCountBinding::Fixed,
        minimum: 1,
        maximum: 1,
        predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
        distinct: true,
        chooser: TargetChooser::AbilityController,
    }]
}

/// One `counter` for each `per` damage the shield recorded, rounded down.
pub(crate) fn prevention_counter_program(counter: crate::CounterKind, per: i64) -> Program {
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let prevented = Register::new(2, ValueType::Int);
    let counter_kind = Register::new(3, ValueType::Int);
    let divisor = Register::new(4, ValueType::Int);
    let counters = Register::new(5, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target, ability, prevented],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CounterChangeProposal]),
        operations: vec![
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::ConstInt {
                out: divisor,
                value: per,
            },
            Operation::CheckedDivide {
                out: counters,
                dividend: prevented,
                divisor,
                rounding: vizier_rules::IntegerDivisionRounding::Floor,
            },
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::CounterChange,
                inputs: vec![target, counter_kind, counters],
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn schedule_linked_program(
    boundary_value: ScheduleBoundaryKind,
    kind: AbilityKind,
) -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let boundary = Register::new(1, ValueType::ScheduleBoundary);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: match kind {
            AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
            AbilityKind::Triggered => ProgramKind::TriggerResolution,
            AbilityKind::Static => {
                unreachable!("scheduled payloads are never static abilities")
            }
        },
        parameters: vec![ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::ScheduleProgram,
        )]),
        operations: vec![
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
        ],
    }
}

fn target_effects_and_scheduled_source(
    immediate: &[EffectSpec],
    boundary_value: ScheduleBoundaryKind,
) -> Option<Program> {
    if immediate.is_empty() {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    let source = Register::new(1, ValueType::Object);
    let ability = Register::new(2, ValueType::Ability);
    let source_target = Register::new(3, ValueType::Target);
    let mut registers = crate::compiler_object_set::RegisterAllocator::after(source_target);
    let mut capabilities = BTreeSet::from([
        Capability::TargetValidation,
        Capability::CoreAction(ActionKind::ScheduleProgram),
    ]);
    let mut operations = vec![Operation::ValidateTarget {
        target,
        target_spec: 1,
    }];
    for effect in immediate {
        let amount = registers.next(ValueType::Int);
        let (value, operation, capability) = target_amount_operation(effect, target, amount)?;
        operations.push(Operation::ConstInt { out: amount, value });
        operations.push(operation);
        capabilities.insert(capability);
    }
    let boundary = registers.next(ValueType::ScheduleBoundary);
    operations.extend([
        Operation::AsTarget {
            out: source_target,
            input: source,
        },
        Operation::Capture {
            capture_tag: SCHEDULED_OBJECT_CAPTURE,
            value: source_target,
        },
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
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, source, ability],
        captures: vec![CaptureSpec {
            tag: SCHEDULED_OBJECT_CAPTURE,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Target,
        }],
        required_capabilities: capabilities,
        operations,
    })
}

fn target_amount_operation(
    effect: &EffectSpec,
    target: Register,
    amount: Register,
) -> Option<(i64, Operation, Capability)> {
    match effect {
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: crate::NumberExpr::Constant(value),
            recipient: EffectRecipient::Target,
        }) => Some((
            *value,
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Damage,
                inputs: vec![target, amount],
            },
            Capability::DamageProposal,
        )),
        EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
            amount: crate::DamagePreventionAmount::Next(crate::NumberExpr::Constant(value)),
            subject: crate::DamagePreventionSubject::Recipient(EffectRecipient::Target),
            source: crate::DamageSourceSpec::Any,
            kind: crate::PreventedDamageKind::Any,
            rider: crate::DamagePreventionRider::None,
        }) => Some((
            *value,
            Operation::ApplyAction {
                kind: ActionKind::CreatePreventionShield,
                inputs: vec![target, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Capability::CoreAction(ActionKind::CreatePreventionShield),
        )),
        _ => None,
    }
}

/// Sacrifices the card a scheduled move placed under the source's controller.
///
/// The armed ability keeps the moved card, so it resolves that card's current
/// incarnation and sacrifices it; a card that has since left the battlefield has
/// no current object and nothing is sacrificed.
pub(crate) fn control_loss_sacrifice_program() -> Program {
    let subject = Register::new(0, ValueType::Object);
    let current = Register::new(1, ValueType::Object);
    let victim = Register::new(2, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::SacrificeObject),
        ]),
        operations: vec![
            Operation::Query {
                out: current,
                kind: vizier_rules::QueryKind::CurrentObject,
                inputs: vec![subject],
            },
            Operation::AsTarget {
                out: victim,
                input: current,
            },
            Operation::ApplyAction {
                kind: ActionKind::SacrificeObject,
                inputs: vec![victim],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn linked_captured_object_move_program(
    destination: ZoneMoveDestination,
    follow_card: bool,
) -> Program {
    linked_object_move(destination, follow_card.then_some(QueryKind::CurrentObject))
}

/// A zone-change trigger can find only the object that the observed move
/// produced (400.7). A subsequent zone change breaks the link.
pub(crate) fn linked_successor_exile_program() -> Program {
    linked_object_move(
        ZoneMoveDestination::SharedRegion {
            region: vizier_rules::RegionKind::Exile,
            placement: ZoneMovePlacement::Top,
        },
        Some(QueryKind::ImmediateSuccessor),
    )
}

fn linked_object_move(destination: ZoneMoveDestination, lookup: Option<QueryKind>) -> Program {
    let subject = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let current = Register::new(2, ValueType::Object);
    let target = Register::new(3, ValueType::Target);
    let owner = Register::new(4, ValueType::Player);
    let destination_region = Register::new(5, ValueType::Region);
    let (owner_query, region, region_owner) = match destination {
        ZoneMoveDestination::OwnerHand => (
            Some(Operation::Query {
                out: owner,
                kind: QueryKind::Owner,
                inputs: vec![target],
            }),
            vizier_rules::RegionKind::Hand,
            Some(owner),
        ),
        ZoneMoveDestination::SharedRegion {
            region: vizier_rules::RegionKind::Exile,
            placement: ZoneMovePlacement::Top,
        } => (None, vizier_rules::RegionKind::Exile, None),
        _ => unreachable!("unsupported captured-object schedule destination"),
    };
    let mut capabilities = BTreeSet::from([Capability::RegionQuery, Capability::ZoneMoveProposal]);
    let mut operations = Vec::new();
    if let Some(kind) = lookup {
        capabilities.insert(Capability::StateQuery);
        operations.push(Operation::Query {
            out: current,
            kind,
            inputs: vec![subject],
        });
    }
    operations.push(Operation::AsTarget {
        out: target,
        input: if lookup.is_some() { current } else { subject },
    });
    if let Some(owner_query) = owner_query {
        capabilities.insert(Capability::OwnerQuery);
        operations.push(owner_query);
    }
    operations.extend([
        Operation::ResolveRegion {
            out: destination_region,
            kind: region,
            owner: region_owner,
        },
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::ZoneMove,
            inputs: vec![target, destination_region, controller],
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject, controller],
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations,
    }
}

pub(crate) fn linked_destroy_program(
    condition: Option<&EffectCondition>,
    regeneration_allowed_value: bool,
) -> Program {
    match condition {
        Some(EffectCondition::ObjectAttackedThisTurn) => {
            return linked_conditional_destroy_program(true);
        }
        Some(EffectCondition::ObjectDidNotAttackThisTurn) => {
            return linked_conditional_destroy_program(false);
        }
        Some(
            EffectCondition::ObjectCouldAttackThisTurn
            | EffectCondition::ObjectBlockedOrWasBlockedSinceLastUpkeep
            | EffectCondition::SourceControllerPermanentLeftBattlefieldThisTurn
            | EffectCondition::VoidCondition
            | EffectCondition::SourceControllerCelebration
            | EffectCondition::CreaturesDiedThisTurn,
        ) => {
            unreachable!("scheduled-link shape rejects upkeep combat-history conditions")
        }
        None => {}
        Some(EffectCondition::AbilityActivationsThisTurnAtLeast(_)) => {
            unreachable!("scheduled-link shape rejects activation-count target conditions")
        }
        Some(EffectCondition::ObjectContinuouslyControlledBySinceTurnStart { .. }) => {
            unreachable!("scheduled-link shape rejects object-set target conditions")
        }
        Some(EffectCondition::ObjectInRegion { .. }) => {
            unreachable!("scheduled-link shape rejects region-presence target conditions")
        }
        Some(EffectCondition::ObjectDealtDamageToOpponentThisTurn) => {
            unreachable!("scheduled-link shape rejects damage-history target conditions")
        }
        Some(
            EffectCondition::ObjectSetNonEmpty(_)
            | EffectCondition::ObjectSetCountAtLeast { .. }
            | EffectCondition::ControllerDistinctCreaturePowersAtLeast(_)
            | EffectCondition::ControllerControlsCreaturePowerAtLeast(_)
            | EffectCondition::SpellCastDuringOwnMainPhase
            | EffectCondition::GiftWasPromised
            | EffectCondition::SpellManaSpentAtLeast { .. }
            | EffectCondition::TriggeringSpellManaSpentAtLeast(_)
            | EffectCondition::SpellWasKicked
            | EffectCondition::SpellProwlPaid
            | EffectCondition::SpellUsedTeamwork
            | EffectCondition::SourceControllerMaxSpeed
            | EffectCondition::SourceControllerControlsSnowLand
            | EffectCondition::SourceControllerGraveyardCardTypesAtLeast(_)
            | EffectCondition::AttachedObjectIsBasicLand(_)
            | EffectCondition::AttachedObjectHasColor(_)
            | EffectCondition::AttachedObjectControllerControlsAnother(_)
            | EffectCondition::AttachedObjectHasPermanentType(_)
            | EffectCondition::AttachedObjectHasOtherAura
            | EffectCondition::ResolutionObjectHasSubtype(_)
            | EffectCondition::ResolutionObjectMatches(_)
            | EffectCondition::AdditionalCostObjectHasPermanentType(_)
            | EffectCondition::AdditionalCostObjectHasPermanentSubtype(_)
            | EffectCondition::TargetIsGreenCreature
            | EffectCondition::TargetHasColor(_)
            | EffectCondition::SourceControllerIsActivePlayer
            | EffectCondition::ChosenColorIsUniqueMostCommonNontokenColor
            | EffectCondition::OpponentControlsPermanent { .. }
            | EffectCondition::TargetIsSnow
            | EffectCondition::ObjectIsTapped
            | EffectCondition::ObjectIsSuspected
            | EffectCondition::SourceControllerControlsSnowSwamp
            | EffectCondition::TargetHasKeyword(_)
            | EffectCondition::SourceCounterCountAfterChangeAtLeast { .. }
            | EffectCondition::AttachedObjectCounterCountAtLeast { .. }
            | EffectCondition::AttachedObjectCounterCountAfterChangeAtLeast { .. }
            | EffectCondition::SourceCounterCountExact { .. }
            | EffectCondition::SourceCounterCountAtLeast { .. }
            | EffectCondition::OpponentCountersAtLeast(_)
            | EffectCondition::SourceControllerHasCitysBlessing
            | EffectCondition::SourceControllerHasEnduringStory
            | EffectCondition::SourceControllerHandEmpty
            | EffectCondition::SourceControllerHandSizeAtLeast(_)
            | EffectCondition::SourceEquipped
            | EffectCondition::SourcePowerAtLeast(_)
            | EffectCondition::SourceControllerLifeAtMost(_)
            | EffectCondition::SourceControllerControlsOwnCommander
            | EffectCondition::SourceControllerGainedLifeThisTurn
            | EffectCondition::SourceControllerCardsDrawnThisTurnAtLeast(_)
            | EffectCondition::SourceControllerSpellsCastThisTurnAtLeast(_, _)
            | EffectCondition::SourceCountAtLeast { .. }
            | EffectCondition::SourceControllerGraveyardPermanentCardCountAtLeast(_)
            | EffectCondition::SourceControllerGraveyardCardCountAtLeast(_)
            | EffectCondition::SourceControllerGraveyardFilteredCountAtLeast { .. }
            | EffectCondition::Program(_)
            | EffectCondition::Not(_),
        ) => {
            unreachable!("scheduled-link shape rejects object-set presence conditions")
        }
    }
    let subject = Register::new(0, ValueType::Target);
    let regeneration_allowed = Register::new(1, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::DestroyObject)]),
        operations: vec![
            Operation::ConstBool {
                out: regeneration_allowed,
                value: regeneration_allowed_value,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObject,
                inputs: vec![subject, regeneration_allowed],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

include!("compiler_schedule_linked_tail.rs");

#[cfg(test)]
include!("compiler_schedule_test_modules.rs");
