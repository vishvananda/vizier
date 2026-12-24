#[path = "compiler_continuous_effect/attached_object.rs"]
mod attached_object;
#[path = "compiler_continuous_effect/attached_resolution.rs"]
mod attached_resolution;
#[path = "compiler_continuous_effect/target_group_pump.rs"]
mod target_group_pump;
use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, ContributionKind,
    DurationKind, IR_VERSION, Operation, Program, ProgramKind, Register, ValueType,
};

#[path = "compiler_continuous_effect/source_pump.rs"]
mod source_pump;
pub(super) use source_pump::{source_pump_captures, source_pump_contribution};
#[path = "compiler_continuous_effect/source_no_defender.rs"]
mod source_no_defender;
pub(super) use source_no_defender::resolution as source_no_defender_resolution;
#[path = "compiler_continuous_effect/source_keyword_removal.rs"]
mod source_keyword_removal;
pub(super) use source_keyword_removal::resolution as source_keyword_removal_resolution;
#[path = "compiler_continuous_effect/target_power.rs"]
mod target_power;

use crate::compiler_continuous_captures::{
    combined_pump_keyword_captures, effect_captures, recipient_capture,
    source_attachment_keyword_effect_captures, source_controller_effect_captures,
    target_controller_effect_captures, target_effect_captures, target_value_effect_captures,
    value_captures,
};
use crate::{
    AbilitySpec, BasePowerToughnessValue, CounterChangeAmount, EffectDuration, EffectRecipient,
    EffectSpec, GrantedKeyword, NumberExpr, NumberVariable,
};

#[path = "compiler_continuous_effect_color_control.rs"]
mod color_control;
#[cfg(feature = "oracle-grammar")]
pub(crate) use color_control::{captured_color_contribution, source_chosen_color_contribution};
#[path = "compiler_continuous_combat_role.rs"]
mod combat_role;
#[path = "compiler_continuous_effect_composed.rs"]
mod composed;
#[path = "compiler_continuous_effect/conditional_controller.rs"]
mod conditional_controller;
use conditional_controller::conditional_controller_contributions;
#[path = "compiler_continuous_effect/attached_animation.rs"]
pub(crate) mod attached_animation;
#[path = "compiler_continuous_effect_contributions.rs"]
mod contributions;
pub(crate) use contributions::captured_mana_value_power_toughness_contribution;
pub(super) mod controller_damage;
#[path = "compiler_continuous_effect/direct_grant.rs"]
mod direct_grant;
#[path = "compiler_continuous_effect/keyword_removal.rs"]
mod keyword_removal;
#[path = "compiler_continuous_effect/keyword_set.rs"]
mod keyword_set;
#[path = "compiler_continuous_effect_parity.rs"]
pub(crate) mod parity;
#[path = "compiler_continuous_effect_pump.rs"]
mod pump;
#[path = "compiler_continuous_effect/targeted_pump_sequence.rs"]
pub(crate) mod targeted_pump_sequence;

pub(super) use combat_role::captured_unblockable_contribution;
pub(super) use combat_role::{
    blocked_count_pump_resolution, combat_set_pump, object_set_animation_resolution,
    object_set_pump_resolution, rampage_pump_resolution, rampage_resolution,
    related_keyword_resolution, source_combat_role_count_pump_resolution, source_pump_resolution,
};
use combat_role::{
    captured_cant_be_blocked_by_walls_contribution, captured_no_defender_contribution,
    captured_regeneration_prohibition_contribution,
};
use keyword_removal::{
    captured_source_attachment_keyword_removal_contribution,
    captured_target_keyword_removal_contribution,
};
pub(super) use keyword_set::selected_keyword_removal_resolution;
pub(super) use parity::{permanent_count_parity_contributions, permanent_count_parity_resolution};
pub(super) use pump::counted_pump_resolution;
pub(crate) use pump::{destroy_then_set_pump_resolution, object_set_pump_pair_resolution};
pub(super) const TARGET_CAPTURE: u16 = 0;
pub(super) const POWER_CAPTURE: u16 = 1;
pub(super) const TOUGHNESS_CAPTURE: u16 = 2;
pub(super) const KEYWORD_CAPTURE: u16 = 1;
pub(super) const COMBINED_KEYWORD_CAPTURE: u16 = 3;
pub(super) const LAND_TYPE_CAPTURE: u16 = 1;
pub(super) const COLOR_CAPTURE: u16 = 1;
pub(super) const CONTROLLER_CAPTURE: u16 = 1;
pub(super) const SOURCE_RELEASE_CONTROLLER_CAPTURE: u16 = 2;
pub(super) const SOURCE_ATTACHMENT_KEYWORD_CAPTURE: u16 = 0;

#[path = "compiler_continuous_effect/regeneration.rs"]
mod regeneration;

pub(super) fn contributions(spec: &AbilitySpec) -> Vec<Program> {
    if let Some(contributions) = crate::compiler_movement_results::contributions(spec) {
        return contributions;
    }
    if let Some(programs) = crate::compiler_activated_characteristic_bundle::contributions(spec) {
        return programs;
    }
    if let Some(programs) = crate::compiler_converge_consumers::contributions(spec) {
        return programs;
    }
    if let Some(contributions) = attached_animation::contributions(spec) {
        return contributions;
    }

    if crate::compiler_activated_aura_protection::is_chosen_color_grant(spec) {
        return vec![vizier_content_magic::chosen_color_protection::contribution()];
    }
    if let Some(program) = attached_resolution::color_set_contribution(spec) {
        return vec![program];
    }
    if let Some(ordinary) = crate::compiler_radiance::ordinary(spec) {
        return contributions(&ordinary);
    }
    if let Some(programs) = crate::compiler_ascend::branch_contributions(spec) {
        return programs;
    }
    if let Some(programs) = crate::compiler_addendum::contributions(spec) {
        return programs;
    }
    if let Some(programs) = regeneration::contributions(spec) {
        return programs;
    }
    if spec.effects
        == [EffectSpec::ScalarValueChoice(
            crate::compiler_chosen_creature_type::choice(),
        )]
    {
        return vec![vizier_content_magic::chosen_creature_type::contribution()];
    }
    if spec.effects
        == [EffectSpec::ScalarValueChoice(
            crate::compiler_chosen_creature_type::attached_choice(),
        )]
    {
        return vec![vizier_content_magic::chosen_creature_type::attached_contribution()];
    }
    if let Some(programs) = crate::compiler_chosen_type_pump::contributions(spec) {
        return programs;
    }
    if let Some(programs) = crate::compiler_annihilator_control::contributions(spec) {
        return programs;
    }
    if let Some(programs) = crate::compiler_gift_riders::contributions(spec) {
        return programs;
    }
    if let Some(programs) = crate::compiler_temporary_control::contributions(spec) {
        return programs;
    }
    if let Some(primary) = crate::compiler_modifier_tap::primary(spec) {
        return contributions(&primary);
    }
    if let Some(programs) = crate::compiler_pump_scry::contributions(spec) {
        return programs;
    }
    if let Some(contributions) = crate::compiler_banding_removal::contributions(spec) {
        return contributions;
    }
    if let Some(plan) = crate::compiler_schedule::analyze(spec) {
        return plan.continuous_programs;
    }
    if let Some(contributions) = object_set_animation_contributions(spec) {
        return contributions;
    }
    if let Some(contributions) = crate::compiler_value_choice::landwalk_contributions(spec) {
        return contributions;
    }
    if let Some(contributions) = keyword_set::selected_keyword_removal_contributions(spec) {
        return contributions;
    }
    if let Some(contributions) = characteristic_contributions(spec) {
        return contributions;
    }
    if spec.effects.as_slice()
        == [EffectSpec::CanAttackAsThoughNoDefenderUntilEndOfTurn { selector: None }]
    {
        return vec![source_no_defender::contribution()];
    }
    if spec.kind == crate::AbilityKind::Triggered
        && spec.duration.is_none()
        && spec.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == crate::TriggerEventKind::BecomesBlocking
                && trigger.subject == crate::TriggerSubject::Source
        })
        && matches!(
            spec.effects.as_slice(),
            [EffectSpec::RemoveKeyword {
                recipient: EffectRecipient::Source,
                ..
            }]
        )
    {
        return vec![captured_target_keyword_removal_contribution()];
    }
    if let Some(contributions) =
        crate::compiler_static::supplemental_conditional_static_effects(spec)
    {
        return contributions;
    }
    if let Some(contributions) = conditional_controller_contributions(spec) {
        return contributions;
    }
    if let Some(contributions) = targeted_pump_sequence::contributions(spec) {
        return contributions;
    }
    if let Some(contributions) = crate::compiler_conditional_toughness_pump::contributions(spec) {
        return contributions;
    }
    if let Some(contributions) = pump::contributions(spec) {
        return contributions;
    }
    if let Some(program) = direct_grant::contribution(spec) {
        return vec![program];
    }
    crate::compiler_mana_replacement::continuous_contributions(spec)
        .unwrap_or_else(|| contributions::explicit_contributions(spec))
}

/// Grant, colour, controller and prohibition contributions, split for size.
fn granted_and_relational_contributions(effects: &[EffectSpec]) -> Vec<Program> {
    if let Some(programs) = controller_damage::characteristic_contributions(effects) {
        return programs;
    }
    match effects {
        [
            EffectSpec::GrantKeyword {
                keyword,
                recipient: EffectRecipient::Source,
            },
            EffectSpec::ReplacementEffect(
                crate::ReplacementEffectSpec::UntapDuringControllersUntapStep {
                    recipient: EffectRecipient::Source,
                },
            ),
            EffectSpec::SetTapped {
                tapped: true,
                recipient: EffectRecipient::Source,
            },
        ] => vec![constant_keyword_contribution_for_capture(
            *keyword,
            recipient_capture(EffectRecipient::Source).expect("source capture"),
        )],
        [
            EffectSpec::GrantKeyword {
                keyword: first,
                recipient: EffectRecipient::Target,
            },
            EffectSpec::GrantKeyword {
                keyword: second,
                recipient: EffectRecipient::Target,
            },
        ] if first != second => vec![
            constant_keyword_contribution_for_capture(*first, target_effect_captures()[0]),
            constant_keyword_contribution_for_capture(*second, target_effect_captures()[0]),
        ],
        [
            EffectSpec::GrantKeyword {
                keyword,
                recipient: EffectRecipient::Target,
            },
            EffectSpec::GiveAbility {
                granted_ability_ordinal: ordinal,
                recipient: EffectRecipient::Target,
                ..
            },
        ] => vec![
            constant_keyword_contribution_for_capture(
                *keyword,
                CaptureSpec {
                    tag: TARGET_CAPTURE,
                    kind: CaptureKind::LockedTarget,
                    value_type: ValueType::Target,
                },
            ),
            crate::compiler_static::targeted_grant_ability_program(*ordinal, false),
        ],
        [
            EffectSpec::Pump {
                recipient: EffectRecipient::Source,
                ..
            },
            EffectSpec::CanAttackAsThoughNoDefenderUntilEndOfTurn { selector: None },
        ] => vec![
            captured_power_toughness_contribution(),
            captured_no_defender_contribution(),
        ],
        [
            EffectSpec::Pump {
                recipient: pump_recipient,
                ..
            },
            EffectSpec::GrantKeyword {
                recipient: keyword_recipient,
                ..
            },
        ] if pump_recipient == keyword_recipient => vec![
            captured_power_toughness_contribution(),
            captured_keyword_contribution_at(COMBINED_KEYWORD_CAPTURE),
        ],
        [
            EffectSpec::GrantKeyword {
                keyword,
                recipient: EffectRecipient::Target,
                ..
            },
            EffectSpec::RampageGrant {
                recipient: EffectRecipient::Target,
                granted_ability_ordinal,
                only_if_absent,
                ..
            },
        ] => vec![
            constant_keyword_contribution_for_capture(*keyword, target_effect_captures()[0]),
            crate::compiler_static::targeted_grant_ability_program(
                *granted_ability_ordinal,
                *only_if_absent,
            ),
        ],
        [EffectSpec::SetColor(_)] => vec![color_control::captured_color_contribution()],
        [EffectSpec::ScalarValueChoice(choice)]
            if *choice == crate::compiler_value_choice::optional_source_colors() =>
        {
            vec![vizier_content_magic::chosen_colors::contribution()]
        }
        [EffectSpec::ScalarValueChoice(choice)]
            if *choice == crate::compiler_value_choice::target_color_and_set() =>
        {
            vec![color_control::source_chosen_color_contribution()]
        }
        [
            effect @ EffectSpec::BinaryBranch {
                kind: crate::BinaryBranchKind::PermanentCountParity,
                success,
                failure,
            },
        ] => {
            if color_control::source_controller_transfer_parity(effect).is_some() {
                vec![captured_controller_contribution(
                    source_controller_effect_captures(),
                )]
            } else {
                permanent_count_parity_contributions(success, failure).unwrap_or_default()
            }
        }
        [
            EffectSpec::SetControllerToUniqueGreatestLifePlayer {
                recipient: EffectRecipient::Source,
            }
            | EffectSpec::SetController {
                recipient: EffectRecipient::Source,
                controller:
                    crate::EffectPlayer::Target | crate::EffectPlayer::OpponentOfAbilityController,
            },
        ] => vec![captured_controller_contribution(
            source_controller_effect_captures(),
        )],
        [
            EffectSpec::SetController {
                recipient: EffectRecipient::Target,
                controller: crate::EffectPlayer::AbilityController,
            }
            | EffectSpec::ControlTargetForgoingCombatDamage,
        ] => vec![captured_controller_contribution(
            target_controller_effect_captures(),
        )],
        [effect @ EffectSpec::SetBasicLandTypeUntilSourceLeaves { .. }] => {
            basic_land_type_contributions(effect)
        }
        [EffectSpec::CantBeBlockedUntilEndOfTurn { recipient }] => {
            vec![combat_role::unblockable_contribution(*recipient)]
        }
        [EffectSpec::WallEvasionUntilEndOfTurn] => {
            vec![captured_cant_be_blocked_by_walls_contribution()]
        }
        [
            EffectSpec::RemoveKeyword {
                recipient: EffectRecipient::Target,
                ..
            },
        ]
        | [
            EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                recipient: EffectRecipient::Target,
                ..
            }),
            EffectSpec::RemoveKeyword {
                recipient: EffectRecipient::Target,
                ..
            },
        ] => vec![captured_target_keyword_removal_contribution()],
        [
            EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                recipient: crate::EffectRecipient::AttachedObject,
                ..
            }),
            EffectSpec::RemoveKeywordFromAttachedWhileSource { .. },
        ] => vec![captured_source_attachment_keyword_removal_contribution()],
        _ => Vec::new(),
    }
}

fn characteristic_contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    let composes_characteristics = spec.effects.iter().any(|effect| {
        matches!(
            effect,
            EffectSpec::ChangeCardTypes { .. }
                | EffectSpec::ModifySupertype { .. }
                | EffectSpec::Primitive(
                    crate::EffectPrimitive::SetBaseCharacteristics {
                        value: BasePowerToughnessValue::RecipientManaValue,
                        ..
                    } | crate::EffectPrimitive::SetBaseCharacteristics {
                        value: BasePowerToughnessValue::TargetPowerPlus(_),
                        ..
                    }
                )
        )
    });
    composes_characteristics.then_some(())?;
    if let [
        effect @ EffectSpec::SetBasicLandTypeUntilSourceLeaves {
            duration: Some(EffectDuration::Permanent),
            ..
        },
    ] = spec.effects.as_slice()
    {
        return Some(basic_land_type_contributions(effect));
    }
    let mut contributions = Vec::new();
    for effect in &spec.effects {
        match effect {
            EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters { .. }) => {}
            EffectSpec::ChangeCardTypes {
                recipient,
                card_types,
                subtype,
                type_change,
            } => contributions.push(captured_card_type_contribution(
                *recipient,
                card_types,
                subtype.as_deref(),
                *type_change,
            )?),
            EffectSpec::ModifySupertype {
                supertype: _,
                recipient: EffectRecipient::Target,
                add,
            } => contributions.push(captured_target_value_contribution(
                1,
                if *add {
                    ContributionKind::GrantSupertype
                } else {
                    ContributionKind::RemoveSupertype
                },
            )),
            EffectSpec::Primitive(crate::EffectPrimitive::SetBaseCharacteristics {
                value:
                    BasePowerToughnessValue::Fixed {
                        toughness: Some(_), ..
                    },
                recipient,
            }) => contributions.push(captured_power_toughness_contribution_for_recipient(
                ContributionKind::SetBasePowerToughness,
                *recipient,
            )?),
            EffectSpec::Primitive(crate::EffectPrimitive::SetBaseCharacteristics {
                value: BasePowerToughnessValue::RecipientManaValue,
                recipient,
            }) => contributions
                .push(contributions::captured_mana_value_power_toughness_contribution(*recipient)?),
            EffectSpec::Primitive(crate::EffectPrimitive::SetBaseCharacteristics {
                value: BasePowerToughnessValue::TargetPowerPlus(_),
                recipient,
            }) => contributions.push(captured_power_toughness_contribution_for_recipient(
                ContributionKind::SetBaseToughness,
                *recipient,
            )?),
            EffectSpec::SetColor(_) => {
                contributions.push(color_control::captured_color_contribution_with_tag(3));
            }
            EffectSpec::GiveAbility {
                granted_ability_ordinal,
                ..
            } => contributions.push(crate::compiler_ability_grant::independent_contribution(
                *granted_ability_ordinal,
            )),
            _ => return None,
        }
    }
    (!contributions.is_empty()).then_some(contributions)
}

fn object_set_animation_contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    let [
        EffectSpec::AnimateObjectSet {
            card_types,
            subtype,
            type_change,
            ..
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(vec![
        captured_base_power_toughness_contribution(),
        captured_card_type_contribution(
            EffectRecipient::Target,
            card_types,
            subtype.as_deref(),
            *type_change,
        )?,
    ])
}

pub(super) fn attached_keyword_entry_resolution(
    amount: i64,
    keyword: crate::GrantedKeyword,
) -> Program {
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let damage = Register::new(2, ValueType::Int);
    let keyword_value = Register::new(3, ValueType::Int);
    let duration = Register::new(4, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target, ability],
        captures: source_attachment_keyword_effect_captures(),
        required_capabilities: BTreeSet::from([
            Capability::DamageProposal,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: damage,
                value: amount,
            },
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Damage,
                inputs: vec![target, damage],
            },
            Operation::ConstInt {
                out: keyword_value,
                value: keyword.runtime_tag(),
            },
            Operation::Capture {
                capture_tag: SOURCE_ATTACHMENT_KEYWORD_CAPTURE,
                value: keyword_value,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::WhileSource,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

include!("compiler_continuous_keyword_removal.rs");

include!("compiler_continuous_characteristic_resolution.rs");

pub(super) fn target_resolution(duration: EffectDuration) -> Program {
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let duration_register = Register::new(2, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, ability],
        captures: target_effect_captures(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Capture {
                capture_tag: TARGET_CAPTURE,
                value: target,
            },
            Operation::ConstDuration {
                out: duration_register,
                value: duration_kind(duration),
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration_register],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(super) use attached_object::{
    choice_resolution as attached_pump_choice_resolution, keyword_resolution_for_attached_object,
    pump_resolution_for_attached_object, set_tapped_attached_object_resolution,
};

pub(super) fn target_set_resolution(duration: EffectDuration, maximum: u16) -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let targets = Register::new(1, ValueType::TargetSet);
    let target = Register::new(2, ValueType::Target);
    let duration_register = Register::new(3, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: target_effect_captures(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::Select {
                out: targets,
                selector: vizier_rules::SelectorKind::LegalTargets,
                inputs: vec![ability],
                maximum,
            },
            Operation::ForEach {
                collection: targets,
                item: target,
                maximum,
                authority: vizier_rules::IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::Capture {
                        capture_tag: TARGET_CAPTURE,
                        value: target,
                    },
                    Operation::ConstDuration {
                        out: duration_register,
                        value: duration_kind(duration),
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::CreateContinuousEffect,
                        inputs: vec![ability, duration_register],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn keyword_resolution(
    keyword: crate::GrantedKeyword,
    duration: EffectDuration,
) -> Program {
    target_value_resolution(keyword.runtime_tag(), KEYWORD_CAPTURE, duration)
}

pub(super) fn target_value_resolution_for_keyword_removal(
    keyword: crate::GrantedKeyword,
    duration: EffectDuration,
) -> Program {
    target_value_resolution(keyword.runtime_tag(), KEYWORD_CAPTURE, duration)
}

pub(super) fn basic_land_type_resolution(
    land_type: crate::BasicLandType,
    duration: EffectDuration,
) -> Program {
    target_value_resolution(
        i64::from(land_type.runtime_bit()),
        LAND_TYPE_CAPTURE,
        duration,
    )
}

pub(super) fn supertype_resolution(_add: bool) -> Program {
    target_value_resolution(
        crate::Supertype::Snow.runtime_tag(),
        1,
        EffectDuration::Permanent,
    )
}

pub(super) fn color_resolution(color: crate::ManaColor) -> Program {
    target_value_resolution(color as i64, COLOR_CAPTURE, EffectDuration::Permanent)
}

pub(super) fn unique_life_leader_controller_resolution() -> Program {
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let players = Register::new(2, ValueType::PlayerSet);
    let leaders = Register::new(3, ValueType::PlayerSet);
    let leader = Register::new(4, ValueType::Player);
    let controller = Register::new(5, ValueType::Target);
    let duration = Register::new(6, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, ability],
        captures: source_controller_effect_captures(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::Select {
                out: players,
                selector: vizier_rules::SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: leaders,
                selector: vizier_rules::SelectorKind::PlayersInSetWithUniqueGreatestLifeTotal,
                inputs: vec![players],
                maximum: 1,
            },
            Operation::ForEach {
                collection: leaders,
                item: leader,
                maximum: 1,
                authority: vizier_rules::IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::AsTarget {
                        out: controller,
                        input: leader,
                    },
                    Operation::Capture {
                        capture_tag: TARGET_CAPTURE,
                        value: source,
                    },
                    Operation::Capture {
                        capture_tag: CONTROLLER_CAPTURE,
                        value: controller,
                    },
                    Operation::ConstDuration {
                        out: duration,
                        value: DurationKind::Permanent,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::CreateContinuousEffect,
                        inputs: vec![ability, duration],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn controller_resolution(spec: &AbilitySpec) -> Option<Program> {
    if let Some(program) = color_control::source_target_controller_resolution(spec) {
        return Some(program);
    }
    let [
        EffectSpec::SetController {
            recipient: EffectRecipient::Target,
            controller: crate::EffectPlayer::AbilityController,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let duration = duration_kind(spec.duration.clone()?);
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let controller = Register::new(2, ValueType::Player);
    let controller_target = Register::new(3, ValueType::Target);
    let duration_register = Register::new(4, ValueType::Duration);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, ability, controller],
        captures: target_controller_effect_captures(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::AsTarget {
                out: controller_target,
                input: controller,
            },
            Operation::Capture {
                capture_tag: TARGET_CAPTURE,
                value: target,
            },
            Operation::Capture {
                capture_tag: CONTROLLER_CAPTURE,
                value: controller_target,
            },
            Operation::ConstDuration {
                out: duration_register,
                value: duration,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration_register],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    if spec.kind == crate::AbilityKind::Triggered && spec.targets.is_empty() {
        let subject = Register::new(5, ValueType::Object);
        program.kind = ProgramKind::TriggerResolution;
        program.parameters[0] = subject;
        program
            .required_capabilities
            .remove(&Capability::TargetValidation);
        program.operations[0] = Operation::AsTarget {
            out: target,
            input: subject,
        };
        if matches!(spec.duration, Some(EffectDuration::WhileSource)) {
            let source = Register::new(6, ValueType::Object);
            let battlefield = Register::new(7, ValueType::Region);
            let present = Register::new(8, ValueType::Bool);
            program.parameters.push(source);
            program
                .required_capabilities
                .extend([Capability::RegionQuery, Capability::StateQuery]);
            program.operations.pop();
            let create = std::mem::take(&mut program.operations);
            program.operations = vec![
                Operation::ResolveRegion {
                    out: battlefield,
                    kind: vizier_rules::RegionKind::Battlefield,
                    owner: None,
                },
                Operation::Query {
                    out: present,
                    kind: vizier_rules::QueryKind::ObjectInRegion,
                    inputs: vec![source, battlefield],
                },
                Operation::If {
                    condition: present,
                    then_operations: create,
                    else_operations: Vec::new(),
                },
                Operation::Return,
            ];
        }
    }
    Some(program)
}

fn target_value_resolution(value: i64, value_capture: u16, duration: EffectDuration) -> Program {
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let value_register = Register::new(2, ValueType::Int);
    let duration_register = Register::new(3, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, ability],
        captures: target_value_effect_captures(value_capture),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: [Operation::ValidateTarget {
            target,
            target_spec: 1,
        }]
        .into_iter()
        .chain(target_value_actions(
            [target, ability, value_register, duration_register],
            value,
            value_capture,
            duration,
        ))
        .chain([Operation::Return])
        .collect(),
    }
}

pub(super) fn target_value_actions(
    [target, ability, value_register, duration_register]: [Register; 4],
    value: i64,
    value_capture: u16,
    duration: EffectDuration,
) -> [Operation; 5] {
    [
        Operation::ConstInt {
            out: value_register,
            value,
        },
        Operation::Capture {
            capture_tag: TARGET_CAPTURE,
            value: target,
        },
        Operation::Capture {
            capture_tag: value_capture,
            value: value_register,
        },
        Operation::ConstDuration {
            out: duration_register,
            value: duration_kind(duration),
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration_register],
            continuation_slot: None,
            item_bound: 1,
        },
    ]
}

pub(super) fn pump_resolution(
    power: &NumberExpr,
    toughness: &NumberExpr,
    duration: EffectDuration,
) -> Program {
    power_toughness_resolution(power, Some(toughness), duration)
}

pub(super) fn power_toughness_resolution(
    power: &NumberExpr,
    toughness: Option<&NumberExpr>,
    duration: EffectDuration,
) -> Program {
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let chosen_x = Register::new(2, ValueType::Int);
    let uses_chosen_x = [Some(power), toughness]
        .into_iter()
        .flatten()
        .any(|value| matches!(value, NumberExpr::Variable(NumberVariable::ChosenX)));
    let mut parameters = vec![target, ability];
    if uses_chosen_x {
        parameters.push(chosen_x);
    }
    let mut operations = vec![Operation::ValidateTarget {
        target,
        target_spec: 1,
    }];
    let mut next_register = u16::try_from(parameters.len()).expect("pump parameter count");
    let power = scalar_register(power, chosen_x, &mut next_register, &mut operations);
    let toughness = toughness
        .map(|value| scalar_register(value, chosen_x, &mut next_register, &mut operations));
    let duration_register = Register::new(next_register, ValueType::Duration);
    append_stat_resolution(
        &mut operations,
        target,
        power,
        toughness,
        ability,
        (duration_register, duration),
    );
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: if toughness.is_some() {
            effect_captures()
        } else {
            target_value_effect_captures(POWER_CAPTURE)
        },
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations,
    }
}

fn append_stat_resolution(
    operations: &mut Vec<Operation>,
    recipient: Register,
    power: Register,
    toughness: Option<Register>,
    ability: Register,
    (duration_register, duration): (Register, EffectDuration),
) {
    operations.extend([
        Operation::Capture {
            capture_tag: TARGET_CAPTURE,
            value: recipient,
        },
        Operation::Capture {
            capture_tag: POWER_CAPTURE,
            value: power,
        },
    ]);
    if let Some(toughness) = toughness {
        operations.push(Operation::Capture {
            capture_tag: TOUGHNESS_CAPTURE,
            value: toughness,
        });
    }
    operations.extend([
        Operation::ConstDuration {
            out: duration_register,
            value: duration_kind(duration),
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration_register],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
}

/// Two printed grants share one locked target and one expiry-bearing effect.
pub(super) fn paired_keyword_resolution(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::GrantKeyword {
            keyword: first,
            recipient: EffectRecipient::Target,
        },
        EffectSpec::GrantKeyword {
            keyword: second,
            recipient: EffectRecipient::Target,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if first == second
        || !matches!(
            spec.kind,
            crate::AbilityKind::Spell | crate::AbilityKind::Triggered
        )
        || spec.targets.len() != 1
        || spec.duration != Some(EffectDuration::UntilEndOfTurn)
    {
        return None;
    }
    let mut program = target_resolution(EffectDuration::UntilEndOfTurn);
    if spec.kind == crate::AbilityKind::Triggered {
        program.kind = ProgramKind::TriggerResolution;
    }
    Some(program)
}

pub(super) fn combined_pump_keyword_resolution(spec: &AbilitySpec) -> Option<Program> {
    if let Some(program) = crate::compiler_domain_pump::lower(spec) {
        return Some(program);
    }
    let [
        EffectSpec::Pump {
            power,
            toughness,
            recipient: pump_recipient,
        },
        EffectSpec::GrantKeyword {
            keyword,
            recipient: keyword_recipient,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (pump_recipient == keyword_recipient).then_some(())?;
    let duration = spec.duration.clone()?;
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let chosen_x = Register::new(2, ValueType::Int);
    let uses_chosen_x = [power, toughness]
        .into_iter()
        .any(|value| matches!(value, NumberExpr::Variable(NumberVariable::ChosenX)));
    let mut parameters = vec![target, ability];
    if uses_chosen_x {
        parameters.push(chosen_x);
    }
    let mut operations = vec![Operation::ValidateTarget {
        target,
        target_spec: 1,
    }];
    let mut next_register = u16::try_from(parameters.len()).expect("pump parameter count");
    let power = scalar_register(power, chosen_x, &mut next_register, &mut operations);
    let toughness = scalar_register(toughness, chosen_x, &mut next_register, &mut operations);
    let keyword_register = Register::new(next_register, ValueType::Int);
    next_register += 1;
    let duration_register = Register::new(next_register, ValueType::Duration);
    operations.extend([
        Operation::ConstInt {
            out: keyword_register,
            value: keyword.runtime_tag(),
        },
        Operation::Capture {
            capture_tag: TARGET_CAPTURE,
            value: target,
        },
        Operation::Capture {
            capture_tag: POWER_CAPTURE,
            value: power,
        },
        Operation::Capture {
            capture_tag: TOUGHNESS_CAPTURE,
            value: toughness,
        },
        Operation::Capture {
            capture_tag: COMBINED_KEYWORD_CAPTURE,
            value: keyword_register,
        },
        Operation::ConstDuration {
            out: duration_register,
            value: duration_kind(duration),
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration_register],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: combined_pump_keyword_captures(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations,
    })
}

pub(super) fn self_pump_no_defender_resolution(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Pump {
            power,
            toughness,
            recipient: EffectRecipient::Source,
        },
        EffectSpec::CanAttackAsThoughNoDefenderUntilEndOfTurn { selector: None },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(power_toughness_resolution(
        power,
        Some(toughness),
        spec.duration.clone()?,
    ))
}

pub(super) fn combined_keyword_ability_resolution(spec: &AbilitySpec) -> Option<Program> {
    composed::combined_keyword_ability_resolution(spec)
}

pub(super) fn captured_power_toughness_contribution() -> Program {
    captured_power_toughness_contribution_for(ContributionKind::ModifyPowerToughness)
}

pub(super) fn captured_base_power_toughness_contribution() -> Program {
    captured_power_toughness_contribution_for(ContributionKind::SetBasePowerToughness)
}

fn captured_power_toughness_contribution_for(kind: ContributionKind) -> Program {
    captured_power_toughness_contribution_for_recipient(kind, EffectRecipient::Target)
        .expect("target is a characteristic recipient")
}

fn captured_power_toughness_contribution_for_recipient(
    kind: ContributionKind,
    recipient: EffectRecipient,
) -> Option<Program> {
    Some(captured_stat_contribution(
        kind,
        recipient_capture(recipient)?,
    ))
}

pub(super) fn captured_power_toughness_contribution_at_capture(capture: CaptureSpec) -> Program {
    captured_stat_contribution(ContributionKind::ModifyPowerToughness, capture)
}

fn captured_stat_contribution(kind: ContributionKind, capture: CaptureSpec) -> Program {
    let power = Register::new(0, ValueType::Int);
    let toughness = Register::new(1, ValueType::Int);
    let mut captures = vec![capture];
    let assigned_values = if matches!(
        kind,
        ContributionKind::SetBasePower | ContributionKind::SetBaseToughness
    ) {
        vec![(capture.tag + 1, power)]
    } else {
        vec![(capture.tag + 1, power), (capture.tag + 2, toughness)]
    };
    captures.extend(assigned_values.iter().map(|(tag, _)| CaptureSpec {
        tag: *tag,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Int,
    }));
    let mut operations = assigned_values
        .iter()
        .map(|(tag, register)| Operation::LoadCapture {
            out: *register,
            capture_tag: *tag,
        })
        .collect::<Vec<_>>();
    operations.extend([
        Operation::EmitContribution {
            kind,
            inputs: assigned_values
                .iter()
                .map(|(_, register)| *register)
                .collect(),
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures,
        required_capabilities: BTreeSet::new(),
        operations,
    }
}

pub(super) fn captured_keyword_contribution() -> Program {
    captured_keyword_contribution_at(KEYWORD_CAPTURE)
}

pub(super) fn captured_keyword_captures() -> Vec<CaptureSpec> {
    target_value_effect_captures(KEYWORD_CAPTURE)
}

pub(super) fn captured_keyword_contribution_at(keyword_capture: u16) -> Program {
    captured_keyword_contribution_for_capture(
        CaptureSpec {
            tag: TARGET_CAPTURE,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        },
        keyword_capture,
    )
}

fn captured_keyword_contribution_for_capture(
    target_capture: CaptureSpec,
    keyword_capture: u16,
) -> Program {
    let keyword = Register::new(0, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: vec![
            target_capture,
            CaptureSpec {
                tag: keyword_capture,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ],
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::LoadCapture {
                out: keyword,
                capture_tag: keyword_capture,
            },
            Operation::EmitContribution {
                kind: ContributionKind::GrantKeyword,
                inputs: vec![keyword],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn constant_keyword_contribution_for_capture(
    keyword: GrantedKeyword,
    capture: CaptureSpec,
) -> Program {
    let keyword_register = Register::new(0, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: vec![capture],
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstInt {
                out: keyword_register,
                value: keyword.runtime_tag(),
            },
            Operation::EmitContribution {
                kind: ContributionKind::GrantKeyword,
                inputs: vec![keyword_register],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn constant_power_toughness_contribution_for_capture(
    power: i64,
    toughness: i64,
    capture: CaptureSpec,
) -> Program {
    let power_register = Register::new(0, ValueType::Int);
    let toughness_register = Register::new(1, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: vec![capture],
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstInt {
                out: power_register,
                value: power,
            },
            Operation::ConstInt {
                out: toughness_register,
                value: toughness,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ModifyPowerToughness,
                inputs: vec![power_register, toughness_register],
            },
            Operation::Return,
        ],
    }
}

fn captured_basic_land_type_contribution(until_controller_untap: bool) -> Program {
    captured_target_value_contribution(
        LAND_TYPE_CAPTURE,
        if until_controller_untap {
            ContributionKind::SetBasicLandTypeUntilControllerUntap
        } else {
            ContributionKind::SetBasicLandType
        },
    )
}

fn basic_land_type_contributions(effect: &EffectSpec) -> Vec<Program> {
    let until_controller_untap = match effect {
        EffectSpec::SetBasicLandTypeUntilSourceLeaves {
            until_controller_untap,
            ..
        } => *until_controller_untap,
        _ => return Vec::new(),
    };
    vec![captured_basic_land_type_contribution(
        until_controller_untap,
    )]
}

pub(super) fn captured_controller_contribution(captures: Vec<CaptureSpec>) -> Program {
    captured_controller_contribution_with_tag(captures, CONTROLLER_CAPTURE)
}

pub(super) fn captured_controller_contribution_at_capture(
    target_capture: CaptureSpec,
    controller_capture: u16,
) -> Program {
    captured_controller_contribution_with_tag(
        vec![
            target_capture,
            CaptureSpec {
                tag: controller_capture,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Target,
            },
        ],
        controller_capture,
    )
}

fn captured_controller_contribution_with_tag(
    captures: Vec<CaptureSpec>,
    controller_capture: u16,
) -> Program {
    let controller = Register::new(0, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures,
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::LoadCapture {
                out: controller,
                capture_tag: controller_capture,
            },
            Operation::EmitContribution {
                kind: ContributionKind::SetControllerToCapturedPlayer,
                inputs: vec![controller],
            },
            Operation::Return,
        ],
    }
}

fn captured_target_value_contribution(
    value_capture: u16,
    contribution: ContributionKind,
) -> Program {
    let value = Register::new(0, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: target_value_effect_captures(value_capture),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::LoadCapture {
                out: value,
                capture_tag: value_capture,
            },
            Operation::EmitContribution {
                kind: contribution,
                inputs: vec![value],
            },
            Operation::Return,
        ],
    }
}

#[path = "compiler_continuous_card_types.rs"]
mod card_types;
pub(crate) use card_types::captured_card_type_contribution;

#[path = "compiler_continuous_scalar.rs"]
mod scalar;
pub(super) use scalar::duration_kind;
use scalar::{capture_characteristic_values, scalar_register};
