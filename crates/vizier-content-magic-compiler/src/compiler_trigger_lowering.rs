#[path = "compiler_trigger_player_change.rs"]
mod player_change;
use std::collections::BTreeSet;

use super::{BasicLandType, EffectSpec, TriggerEffect, TriggerPlayer};
use crate::AbilityKind;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, IR_VERSION,
    IterationAuthority, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register,
    SelectorKind, ValueType,
};

#[path = "compiler_trigger_lowering_damage_recipient.rs"]
pub(crate) mod damage_recipient;

pub(crate) fn lower_attached_keyword_entry(effects: &[EffectSpec]) -> Option<Program> {
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: crate::NumberExpr::Constant(amount),
            recipient: crate::EffectRecipient::AttachedObject,
        }),
        EffectSpec::RemoveKeywordFromAttachedWhileSource { keyword },
    ] = effects
    else {
        return None;
    };
    Some(crate::compiler_continuous_effect::attached_keyword_entry_resolution(*amount, *keyword))
}

pub(crate) fn lower_unblocked_combat_damage_optional(spec: &crate::AbilitySpec) -> Option<Program> {
    is_unblocked_assignment_and_discard(spec)
        .then(vizier_content_magic::unblocked_assignment_and_discard::program)
}

pub(crate) fn is_unblocked_assignment_and_discard(spec: &crate::AbilitySpec) -> bool {
    spec.kind == crate::AbilityKind::Triggered
        && spec.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == crate::TriggerEventKind::AttackerUnblocked
                && trigger.subject == crate::TriggerSubject::AttachedObject
        })
        && matches!(
            spec.effects.as_slice(),
            [
                EffectSpec::CreateRuleEffect {
                    rule: vizier_rules::CapturedRuleKind::AssignsNoCombatDamage,
                    recipient: crate::EffectRecipient::TriggerEventObject,
                    duration: crate::EffectDuration::UntilEndOfTurn,
                },
                EffectSpec::RandomDiscard {
                    count: crate::NumberExpr::Constant(1),
                    recipient: crate::EffectRecipient::TriggerEventPlayer,
                },
            ]
        )
}

pub(crate) fn lower_targeted_keyword_removal(effects: &[EffectSpec]) -> Option<Program> {
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: crate::NumberExpr::Constant(amount),
            recipient: crate::EffectRecipient::Target,
        }),
        EffectSpec::RemoveKeyword {
            keyword,
            recipient: crate::EffectRecipient::Target,
        },
    ] = effects
    else {
        return None;
    };
    Some(crate::compiler_continuous_effect::targeted_keyword_removal_resolution(*amount, *keyword))
}

#[path = "compiler_triggers/observed_object_keyword.rs"]
mod observed_object;
pub(crate) use observed_object::{
    lower_combat_object_regeneration_prohibition, lower_event_object_keyword,
};

pub(crate) fn lower_source_tap_and_controller_damage(effects: &[EffectSpec]) -> Option<Program> {
    let [
        EffectSpec::SetTapped {
            tapped: true,
            recipient: crate::EffectRecipient::Source,
        },
        EffectSpec::TriggerPlayerChange {
            effect:
                TriggerEffect::DealDamage {
                    player: TriggerPlayer::AbilityController,
                    amount,
                },
        },
    ] = effects
    else {
        return None;
    };
    let source = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let tapped = Register::new(2, ValueType::Bool);
    let amount_register = Register::new(3, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::DamageProposal,
            Capability::CoreAction(ActionKind::SetObjectTapped),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target: source,
                target_spec: 1,
            },
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: vec![source, tapped],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ConstInt {
                out: amount_register,
                value: *amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![controller, amount_register],
            },
            Operation::Return,
        ],
    })
}

pub(crate) fn lower_unblocked_attacker_remove(effects: &[EffectSpec]) -> Option<Program> {
    let [
        EffectSpec::SetTapped {
            tapped: false,
            recipient: crate::EffectRecipient::Source,
        },
        EffectSpec::ChangeCombatMembership {
            kind: vizier_rules::CombatMembershipKind::Remove,
            selection: crate::ObjectSetSelection::Single(crate::EffectRecipient::Source),
        },
    ] = effects
    else {
        return None;
    };
    Some(unblocked_attacker_program())
}

pub(crate) fn unblocked_attacker_program() -> Program {
    let source = Register::new(0, ValueType::Object);
    let target = Register::new(1, ValueType::Target);
    let tapped = Register::new(2, ValueType::Bool);
    let objects = Register::new(3, ValueType::ObjectSet);
    let membership = Register::new(4, ValueType::CombatMembership);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::SetObjectTapped),
            Capability::CoreAction(ActionKind::ChangeCombatMembership),
        ]),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: source,
            },
            Operation::ConstBool {
                out: tapped,
                value: false,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: vec![target, tapped],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::AsObjectSet {
                out: objects,
                input: source,
            },
            Operation::ConstCombatMembership {
                out: membership,
                value: vizier_rules::CombatMembershipKind::Remove,
            },
            Operation::ApplyAction {
                kind: ActionKind::ChangeCombatMembership,
                inputs: vec![membership, objects],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn lower_optional_target_and_source_untap(spec: &crate::AbilitySpec) -> Option<Program> {
    if spec.kind != crate::AbilityKind::Triggered || spec.targets.len() != 1 {
        return None;
    }
    if !matches!(
        spec.effects.as_slice(),
        [
            EffectSpec::SetTapped {
                tapped: false,
                recipient: crate::EffectRecipient::Target,
            },
            EffectSpec::SetTapped {
                tapped: false,
                recipient: crate::EffectRecipient::Source,
            },
        ]
    ) {
        return None;
    }
    let player = Register::new(0, ValueType::Player);
    let target = Register::new(1, ValueType::Target);
    let source = Register::new(2, ValueType::Object);
    let source_target = Register::new(3, ValueType::Target);
    let untapped = Register::new(4, ValueType::Bool);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, target, source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::SetObjectTapped),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::AsTarget {
                out: source_target,
                input: source,
            },
            Operation::ConstBool {
                out: untapped,
                value: false,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: vec![target, untapped],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: vec![source_target, untapped],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

pub(crate) fn lower_controller_and_creature_damage(spec: &crate::AbilitySpec) -> Option<Program> {
    if spec.kind != crate::AbilityKind::Triggered || !spec.targets.is_empty() {
        return None;
    }
    let [
        EffectSpec::TriggerPlayerChange {
            effect:
                TriggerEffect::DealDamage {
                    player: TriggerPlayer::AbilityController,
                    amount: player_amount,
                },
        },
        EffectSpec::Primitive(crate::EffectPrimitive::MassDamage {
            opponents_only: false,
            exclude_source: false,
            amount: crate::NumberExpr::Constant(creature_amount),
            permanent_types,
            required_subtypes,
            excluded_subtypes,
            keyword: None,
            attacking: false,
            players: false,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if permanent_types != &[crate::PermanentType::Creature]
        || !required_subtypes.is_empty()
        || !excluded_subtypes.is_empty()
    {
        return None;
    }
    let controller = Register::new(0, ValueType::Player);
    let player_damage = Register::new(1, ValueType::Int);
    let battlefield = Register::new(2, ValueType::Region);
    let type_mask = Register::new(3, ValueType::Int);
    let creatures = Register::new(4, ValueType::ObjectSet);
    let controlled_creatures = Register::new(5, ValueType::ObjectSet);
    let creature = Register::new(6, ValueType::Object);
    let creature_damage = Register::new(7, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DamageProposal,
            Capability::RegionQuery,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: player_damage,
                value: *player_amount,
            },
            Operation::ConstInt {
                out: creature_damage,
                value: *creature_amount,
            },
            Operation::ResolveRegion {
                out: battlefield,
                kind: vizier_rules::RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: type_mask,
                value: i64::from(crate::PermanentType::Creature.runtime_bit()),
            },
            Operation::Select {
                out: creatures,
                selector: vizier_rules::SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![battlefield, type_mask],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: controlled_creatures,
                selector: vizier_rules::SelectorKind::ObjectsInSetControlledByPlayer,
                inputs: vec![creatures, controller],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Simultaneous {
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS + 1,
                operations: vec![
                    Operation::ProposeEvent {
                        kind: ProposalKind::Damage,
                        inputs: vec![controller, player_damage],
                    },
                    Operation::ForEach {
                        collection: controlled_creatures,
                        item: creature,
                        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                        authority: vizier_rules::IterationAuthority::FiniteCollection,
                        operations: vec![Operation::ProposeEvent {
                            kind: ProposalKind::Damage,
                            inputs: vec![creature, creature_damage],
                        }],
                    },
                ],
            },
            Operation::Return,
        ],
    })
}

pub(crate) fn is_optional_entry_transform(effects: &[crate::EffectSpec]) -> bool {
    matches!(
        effects,
        [crate::EffectSpec::Primitive(crate::EffectPrimitive::Optional { chooser: None, effects })]
            if matches!(effects.as_slice(), [effect] if matches!(
                effect.as_ref(),
                crate::EffectSpec::Transform { recipient: crate::EffectRecipient::TriggerEventObject }
            ))
    )
}

pub(crate) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    if is_optional_entry_transform(std::slice::from_ref(effect)) {
        return Some(vizier_content_magic::convert_program::optional_entered_object());
    }
    if let Some(program) = crate::compiler_convert_trigger::lower(effect) {
        return Some(program);
    }
    if let EffectSpec::Primitive(crate::EffectPrimitive::MoveResolutionObject {
        object: 0,
        destination:
            crate::ZoneMoveDestination::OwnerRegion {
                region: vizier_rules::RegionKind::Battlefield,
                placement: crate::ZoneMovePlacement::Top,
            },
        entry: Some((counter, count)),
    }) = effect
    {
        return Some(vizier_content_magic::return_with_counter::program(
            *counter, *count,
        ));
    }

    if let EffectSpec::Meld(meld) = effect {
        return Some(crate::compiler_meld_program::resolution(
            meld.attacking,
            ProgramKind::TriggerResolution,
        ));
    }
    if matches!(
        effect,
        EffectSpec::Transform {
            recipient: crate::EffectRecipient::Source
        }
    ) {
        let mut program = crate::compiler_activated::transform::lower_source();
        program.kind = ProgramKind::TriggerResolution;
        return Some(program);
    }
    if let EffectSpec::DestroyObject {
        recipient: crate::EffectRecipient::TriggerEventObject,
        regeneration_allowed,
    } = effect
    {
        return Some(damage_recipient::destroy_event_recipient(
            *regeneration_allowed,
        ));
    }
    crate::compiler_triggers::entry_tapped::lower_effect(effect)
        .or_else(|| crate::compiler_triggers::entry_energy::lower(effect))
        .or_else(|| crate::compiler_draw_choose_cards::lower_effect(effect))
        .or_else(|| crate::compiler_trigger_cardpack_lowering::lower_effect(effect))
        .or_else(|| crate::compiler_firebending::lower_effect(effect))
        .or_else(|| crate::compiler_turn_mana::lower_effect(effect))
        .or_else(|| crate::compiler_discard_followup::lower(effect, AbilityKind::Triggered))
        .or_else(|| super::source_entry_return::lower_discard_draw(effect))
        .or_else(|| lower_effect_rest(effect))
}

fn lower_effect_rest(effect: &EffectSpec) -> Option<Program> {
    if let EffectSpec::SacrificeObjectSet {
        selector,
        count: Some(count),
        otherwise,
    } = effect
        && !otherwise.is_empty()
    {
        return sacrifice_object_set_or_effects_program(selector, *count, otherwise);
    }
    if matches!(
        effect,
        EffectSpec::ControllerSacrificesNontokenPermanentsOrLoses
    ) {
        return Some(crate::compiler_effects::sacrifice_objects_or_lose_program());
    }
    if matches!(
        effect,
        EffectSpec::PlayerLosesGame {
            recipient: crate::EffectRecipient::AbilityController,
        }
    ) {
        return Some(crate::compiler_effects::player_action_program(
            ActionKind::LoseGame,
            ProgramKind::TriggerResolution,
        ));
    }
    if matches!(effect, EffectSpec::SourceOwnerLosesHalfLifeRoundedUp) {
        return Some(crate::source_owner_life::lose_half_life_rounded_up());
    }
    if let EffectSpec::Primitive(crate::EffectPrimitive::MoveResolutionObject {
        object: 0,
        destination,
        entry: None,
    }) = effect
    {
        return trigger_event_object_move_program(*destination);
    }
    if let EffectSpec::DestroyRelatedObjects {
        selector,
        regeneration_allowed,
    } = effect
    {
        return destroy_related_objects_program(selector, *regeneration_allowed);
    }
    if let EffectSpec::DestroyObject {
        recipient: crate::EffectRecipient::AttachedObject,
        regeneration_allowed,
    } = effect
    {
        return Some(destroy_attached_object_program(*regeneration_allowed));
    }
    if matches!(
        effect,
        EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(crate::TargetMoveSpec {
            destination: crate::ZoneMoveDestination::OwnerHand,
            granted: None,
            optional: false,
            exile_on_departure: false,
        }))
    ) {
        return Some(move_trigger_subject_to_owner_hand_program());
    }
    if let Some(program) = crate::compiler_trigger_controller_binding::lower_optional_action(effect)
    {
        return Some(program);
    }
    Some(match effect {
        EffectSpec::TriggerPlayerDraw { count, .. } => {
            crate::compiler_numeric::player_draw_trigger(*count)
        }
        EffectSpec::TriggerPlayerChange { effect } => player_change::lower(effect)?,
        EffectSpec::ManaProduction {
            output,
            amount: Some(amount),
            ..
        } => crate::compiler_effects::resource_action_program(
            Some(*output as i64),
            i64::from(*amount),
            ProgramKind::TriggerResolution,
        ),
        EffectSpec::TapUntappedBasicLandsAndDealDamage { land_type, .. } => {
            tap_untapped_basic_lands_and_deal_damage_program(*land_type)
        }
        EffectSpec::UpkeepAttachedControllerDamage { amount } => {
            crate::compiler_effects::player_effect_trigger(
                *amount,
                false,
                vizier_rules::ProposalKind::Damage,
            )
        }
        EffectSpec::UpkeepAttachedControllerDamagePreventedByPayment { amount } => {
            crate::compiler_effects::paid_prevention_damage_trigger(*amount)
        }
        EffectSpec::PaymentProtectedDestruction { .. } => {
            crate::compiler_destruction_payment_choice::lower_effect(
                effect,
                crate::AbilityKind::Triggered,
            )?
        }
        EffectSpec::DamageEachPlayerUnlessPaid {
            amount,
            cost,
            alternate_cost,
        } => crate::compiler_effects::each_player_damage_unless_paid_trigger(
            *amount,
            cost,
            alternate_cost,
        )?,
        EffectSpec::CreateDelayedDestroy => crate::compiler_schedule::delayed_destroy_program(),
        EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { .. }) => {
            crate::compiler_continuous_effect::object_set_pump_resolution(
                effect,
                crate::EffectDuration::UntilEndOfTurn,
                ProgramKind::TriggerResolution,
            )
        }
        EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice => {
            crate::compiler_effects::source_sacrifice_program(ProgramKind::TriggerResolution)
        }
        EffectSpec::Primitive(crate::EffectPrimitive::ManageLinkedExile {
            recipient: crate::EffectRecipient::Source,
            kind: crate::LinkedExileProcedureKind::SacrificeSourceAndReturn,
        }) => crate::compiler_linked_exile::source_optional_sacrifice_and_return_program(),
        _ => return None,
    })
}

fn historical_damage_recipient_trigger(amount_value: i64) -> Program {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let recipients = Register::new(2, ValueType::TargetSet);
    let amount = Register::new(3, ValueType::Int);
    let recipient = Register::new(4, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::Select {
                out: recipients,
                selector: SelectorKind::TargetsDamagedBySource,
                inputs: vec![source, controller],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: amount,
                value: amount_value,
            },
            Operation::ForEach {
                collection: recipients,
                item: recipient,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs: vec![recipient, amount],
                }],
            },
            Operation::Return,
        ],
    }
}

/// The one-based target group an opponent fills with the creature they may
/// take when the counted sacrifice cannot be paid.
pub(crate) const OPPONENT_CREATURE_TARGET_GROUP: u16 = 2;

/// Lowers `Sacrifice <count> <lands>. If you can't, <otherwise>.` while
/// retaining the opponent as the chooser for the optional control change.
fn sacrifice_object_set_or_effects_program(
    selector: &crate::ObjectSetSelector,
    count: u16,
    otherwise: &[EffectSpec],
) -> Option<Program> {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let opponent = Register::new(2, ValueType::Target);
    let ability = Register::new(3, ValueType::Ability);
    let mut registers = crate::compiler_object_set::RegisterAllocator::after(ability);
    let (mut operations, objects) = crate::compiler_object_set::select_objects(
        selector,
        Some(source),
        Some((crate::EffectRecipient::AbilityController, controller)),
        &mut registers,
    )?;
    let size = registers.next(ValueType::Int);
    let count_register = registers.next(ValueType::Int);
    let enough = registers.next(ValueType::Bool);
    operations.extend([
        Operation::Query {
            out: size,
            kind: QueryKind::ObjectSetSize,
            inputs: vec![objects],
        },
        Operation::ConstInt {
            out: count_register,
            value: i64::from(count),
        },
        Operation::CompareInt {
            out: enough,
            left: size,
            right: count_register,
            comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
        },
    ]);

    let [
        EffectSpec::SetTapped {
            tapped: true,
            recipient: crate::EffectRecipient::Source,
        },
        EffectSpec::SetController {
            recipient: crate::EffectRecipient::Target,
            controller: crate::EffectPlayer::Target,
        },
    ] = otherwise
    else {
        return None;
    };
    let source_target = registers.next(ValueType::Target);
    let tapped = registers.next(ValueType::Bool);
    let chosen_group = registers.next(ValueType::Int);
    let chosen = registers.next(ValueType::TargetSet);
    let duration = registers.next(ValueType::Duration);
    let creature = registers.next(ValueType::Target);
    let fallback = vec![
        Operation::AsTarget {
            out: source_target,
            input: source,
        },
        Operation::ConstBool {
            out: tapped,
            value: true,
        },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: vec![source_target, tapped],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ValidateTarget {
            target: opponent,
            target_spec: 1,
        },
        Operation::ConstInt {
            out: chosen_group,
            value: i64::from(OPPONENT_CREATURE_TARGET_GROUP),
        },
        Operation::Select {
            out: chosen,
            selector: vizier_rules::SelectorKind::LegalTargetsInGroup,
            inputs: vec![ability, chosen_group],
            maximum: 1,
        },
        Operation::ConstDuration {
            out: duration,
            value: vizier_rules::DurationKind::WhileSource,
        },
        Operation::ForEach {
            collection: chosen,
            item: creature,
            maximum: 1,
            authority: vizier_rules::IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::Capture {
                    capture_tag: crate::compiler_continuous_effect::TARGET_CAPTURE,
                    value: creature,
                },
                Operation::Capture {
                    capture_tag: crate::compiler_continuous_effect::CONTROLLER_CAPTURE,
                    value: opponent,
                },
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    inputs: vec![ability, duration],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ],
        },
    ];
    operations.push(Operation::If {
        condition: enough,
        then_operations: vizier_content_magic::selected_sacrifice::operations(
            controller,
            objects,
            count_register,
            registers.next(ValueType::ObjectSet),
        )
        .to_vec(),
        else_operations: fallback,
    });
    operations.push(Operation::Return);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, controller, opponent, ability],
        captures: crate::compiler_continuous_captures::target_controller_effect_captures()
            .into_iter()
            .chain(vizier_content_magic::selected_sacrifice::CAPTURES)
            .collect(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::TargetValidation,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::ObjectSelection),
            Capability::CoreAction(ActionKind::BatchSacrifice),
            Capability::CoreAction(ActionKind::SetObjectTapped),
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations,
    })
}

fn trigger_event_object_move_program(destination: crate::ZoneMoveDestination) -> Option<Program> {
    if destination == crate::ZoneMoveDestination::OwnerHand {
        return Some(vizier_content_magic::zone_change_return::program(
            vizier_content_magic::zone_change_return::Destination::OwnerHand,
        ));
    }
    if destination == crate::ZoneMoveDestination::SourceControllerBattlefield {
        return Some(vizier_content_magic::zone_change_return::program(
            vizier_content_magic::zone_change_return::Destination::ControllerBattlefield,
        ));
    }
    let object = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let current = Register::new(2, ValueType::Object);
    let target = Register::new(3, ValueType::Target);
    let region = Register::new(4, ValueType::Region);
    let region_kind = match destination {
        crate::ZoneMoveDestination::SharedRegion {
            region,
            placement: crate::ZoneMovePlacement::Top,
        } => region,
        crate::ZoneMoveDestination::SharedRegion { .. }
        | crate::ZoneMoveDestination::SourceControllerBattlefield
        | crate::ZoneMoveDestination::SourceControllerBattlefieldTapped
        | crate::ZoneMoveDestination::OwnerBattlefieldTapped
        | crate::ZoneMoveDestination::OwnerHand
        | crate::ZoneMoveDestination::OwnerRegion { .. }
        | crate::ZoneMoveDestination::PlayerRegion { .. } => return None,
    };
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![object, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: current,
                kind: QueryKind::CurrentObject,
                inputs: vec![object],
            },
            Operation::AsTarget {
                out: target,
                input: current,
            },
            Operation::ResolveRegion {
                out: region,
                kind: region_kind,
                owner: None,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: vec![target, region, controller],
            },
            Operation::Return,
        ],
    })
}

fn destroy_attached_object_program(regeneration_allowed_value: bool) -> Program {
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

fn move_trigger_subject_to_owner_hand_program() -> Program {
    let subject = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let current = Register::new(2, ValueType::Object);
    let target = Register::new(3, ValueType::Target);
    let owner = Register::new(4, ValueType::Player);
    let hand = Register::new(5, ValueType::Region);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::OwnerQuery,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::ZoneMoveProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: current,
                kind: QueryKind::CurrentObject,
                inputs: vec![subject],
            },
            Operation::AsTarget {
                out: target,
                input: current,
            },
            Operation::Query {
                out: owner,
                kind: QueryKind::Owner,
                inputs: vec![target],
            },
            Operation::ResolveRegion {
                out: hand,
                kind: vizier_rules::RegionKind::Hand,
                owner: Some(owner),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: vec![target, hand, controller],
            },
            Operation::Return,
        ],
    }
}
pub(crate) fn destroy_related_objects_program(
    selector: &crate::RelatedObjectSetSelector,
    regeneration_allowed_value: bool,
) -> Option<Program> {
    let subject = Register::new(0, ValueType::Object);
    let mut next = 1;
    let mut operations = Vec::new();
    let objects = crate::compiler_object_set::select_related_objects(
        selector,
        subject,
        &mut next,
        &mut operations,
    )?;
    let regeneration_allowed = Register::new(next, ValueType::Bool);
    operations.extend([
        Operation::ConstBool {
            out: regeneration_allowed,
            value: regeneration_allowed_value,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObjects,
            inputs: vec![objects, regeneration_allowed],
            continuation_slot: None,
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::DestroyObjects),
        ]),
        operations,
    })
}

pub(crate) fn exile_tokens_created_by_source_program() -> Program {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let battlefield = Register::new(2, ValueType::Region);
    let candidates = Register::new(3, ValueType::ObjectSet);
    let created = Register::new(4, ValueType::ObjectSet);
    let exile = Register::new(5, ValueType::Region);
    let item = Register::new(6, ValueType::Object);
    let target = Register::new(7, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source],
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([
            Capability::ControllerQuery,
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
        ]),
        operations: vec![
            Operation::Capture {
                capture_tag: 0,
                value: source,
            },
            Operation::Query {
                out: controller,
                kind: QueryKind::Controller,
                inputs: vec![source],
            },
            Operation::ResolveRegion {
                out: battlefield,
                kind: vizier_rules::RegionKind::Battlefield,
                owner: None,
            },
            Operation::Select {
                out: candidates,
                selector: SelectorKind::ObjectsInRegion,
                inputs: vec![battlefield],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: created,
                selector: SelectorKind::ObjectsInSetCreatedByObject,
                inputs: vec![candidates, source],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ResolveRegion {
                out: exile,
                kind: vizier_rules::RegionKind::Exile,
                owner: None,
            },
            Operation::ForEach {
                collection: created,
                item,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::AsTarget {
                        out: target,
                        input: item,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::ZoneMove,
                        inputs: vec![target, exile, controller],
                    },
                ],
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn sacrifice_source_program() -> Program {
    let source = Register::new(0, ValueType::Object);
    let current = Register::new(1, ValueType::Object);
    let target = Register::new(2, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source],
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::SacrificeObject),
        ]),
        operations: vec![
            Operation::Capture {
                capture_tag: 0,
                value: source,
            },
            Operation::Query {
                out: current,
                kind: QueryKind::CurrentObject,
                inputs: vec![source],
            },
            Operation::AsTarget {
                out: target,
                input: current,
            },
            Operation::ApplyAction {
                kind: ActionKind::SacrificeObject,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

fn controlled_basic_land_damage_program(land_type: BasicLandType) -> Program {
    let player = Register::new(0, ValueType::Player);
    let land_type_register = Register::new(1, ValueType::Int);
    let amount = Register::new(2, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery, Capability::DamageProposal]),
        operations: vec![
            Operation::ConstInt {
                out: land_type_register,
                value: i64::from(land_type.runtime_bit()),
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ControlledBasicLandCount,
                inputs: vec![player, land_type_register],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![player, amount],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn subject_toughness_damage_program() -> Program {
    let subject = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let toughness = Register::new(2, ValueType::Int);
    let zero = Register::new(3, ValueType::Int);
    let amount = Register::new(4, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::ControllerQuery,
            Capability::StateQuery,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: controller,
                kind: QueryKind::Controller,
                inputs: vec![subject],
            },
            Operation::Query {
                out: toughness,
                kind: QueryKind::ObjectToughness,
                inputs: vec![subject],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CheckedSubtractFloorZero {
                out: amount,
                left: toughness,
                right: zero,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![controller, amount],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn source_plus_one_counter_program() -> Program {
    let source = Register::new(0, ValueType::Target);
    let counter_kind = Register::new(1, ValueType::Int);
    let amount = Register::new(2, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CounterChangeProposal]),
        operations: vec![
            Operation::ConstInt {
                out: counter_kind,
                value: crate::CounterKind::PlusOnePlusOne.runtime_tag(),
            },
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![source, counter_kind, amount],
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn player_counter_program(counter: crate::CounterKind, count: u32) -> Program {
    let player = Register::new(0, ValueType::Player);
    let target = Register::new(1, ValueType::Target);
    let counter_kind = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CounterChangeProposal]),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: player,
            },
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::ConstInt {
                out: amount,
                value: i64::from(count),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![target, counter_kind, amount],
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn lower_attached_controller_damage_and_tap(effects: &[EffectSpec]) -> Option<Program> {
    let [
        EffectSpec::UpkeepAttachedControllerDamage { amount },
        EffectSpec::SetTapped {
            tapped: true,
            recipient: crate::EffectRecipient::AttachedObject,
        },
    ] = effects
    else {
        return None;
    };
    let attached = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let amount_register = Register::new(2, ValueType::Int);
    let tapped = Register::new(3, ValueType::Bool);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![attached, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::DamageProposal,
            Capability::CoreAction(ActionKind::SetObjectTapped),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: amount_register,
                value: *amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![player, amount_register],
            },
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: vec![attached, tapped],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

pub(crate) fn tap_untapped_basic_lands_and_deal_damage_program(
    land_type: BasicLandType,
) -> Program {
    let player = Register::new(0, ValueType::Player);
    let battlefield = Register::new(1, ValueType::Region);
    let land_type_register = Register::new(2, ValueType::Int);
    let islands = Register::new(3, ValueType::ObjectSet);
    let controlled = Register::new(4, ValueType::ObjectSet);
    let untapped = Register::new(5, ValueType::ObjectSet);
    let amount = Register::new(6, ValueType::Int);
    let object = Register::new(7, ValueType::Object);
    let target = Register::new(8, ValueType::Target);
    let tapped = Register::new(9, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::DamageProposal,
            Capability::CoreAction(ActionKind::SetObjectTapped),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: battlefield,
                kind: vizier_rules::RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: land_type_register,
                value: i64::from(land_type.runtime_bit()),
            },
            Operation::Select {
                out: islands,
                selector: SelectorKind::ObjectsInRegionByBasicLandType,
                inputs: vec![battlefield, land_type_register],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: controlled,
                selector: SelectorKind::ObjectsInSetControlledByPlayer,
                inputs: vec![islands, player],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: untapped,
                selector: SelectorKind::ObjectsInSetUntapped,
                inputs: vec![controlled],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ObjectSetSize,
                inputs: vec![untapped],
            },
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ForEach {
                collection: untapped,
                item: object,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::AsTarget {
                        out: target,
                        input: object,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::SetObjectTapped,
                        inputs: vec![target, tapped],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![player, amount],
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn subject_counter_program(counter: crate::CounterKind, count: u32) -> Program {
    let subject = Register::new(0, ValueType::Object);
    let target = Register::new(1, ValueType::Target);
    let counter_kind = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CounterChangeProposal]),
        operations: vec![
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::ConstInt {
                out: amount,
                value: i64::from(count),
            },
            Operation::AsTarget {
                out: target,
                input: subject,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![target, counter_kind, amount],
            },
            Operation::Return,
        ],
    }
}
