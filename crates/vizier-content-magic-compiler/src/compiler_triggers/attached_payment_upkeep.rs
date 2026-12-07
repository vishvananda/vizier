//! Typed attached-object triggers for upkeep and resolution payments.

use crate::{
    AbilityAst, AbilityZone, EffectRecipient, EffectSpec, ModeChoiceExtension, ModeChoiceSpec,
    ModeSpec, ResolutionPaymentCostSpec, ResolutionPaymentOutcome, ResolutionPaymentRepetition,
    ResolutionPaymentSpec, SourceTapCondition, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerControllerScope, TriggerEventKind, TriggerPlayer,
    TriggerSpec, TriggerStep, TriggerSubject,
};

pub(crate) fn counter_activation_payment(
    cost: crate::ManaCostExpr,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = attached_creature_trigger(TriggerEventKind::AbilityActivated);
    trigger.activation_cost_filter = TriggerActivationCostFilter::TapsSource;
    trigger.activation_kind_filter = TriggerActivationKindFilter::NonMana;
    trigger.resolution_payment = Some(attached_payment_payment(cost));
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::CounterTarget(crate::EffectRecipient::Target)],
        ),
        "trigger.attached_payment_tapped_nonmana_activation_counter",
        "trigger.attached_payment_tapped_nonmana_activation_counter_or_destroy",
    )
}

pub(crate) fn combat_payment(
    cost: crate::ManaCostExpr,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = attached_creature_trigger(TriggerEventKind::AttackersDeclared);
    trigger.additional_events = vec![TriggerEventKind::BecomesBlocking];
    trigger.resolution_payment = Some(attached_payment_payment(cost));
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![
                EffectSpec::SetTapped {
                    tapped: true,
                    recipient: EffectRecipient::AttachedObject,
                },
                EffectSpec::ChangeCombatMembership {
                    kind: vizier_rules::CombatMembershipKind::Remove,
                    selection: crate::ObjectSetSelection::Single(EffectRecipient::AttachedObject),
                },
                EffectSpec::ChangeCombatMembership {
                    kind: vizier_rules::CombatMembershipKind::BecomeUnblocked,
                    selection: crate::ObjectSetSelection::Related(
                        crate::RelatedObjectSetSelector {
                            subject: EffectRecipient::AttachedObject,
                            relation: crate::ObjectRelationKind::CombatOpponent,
                            filters: vec![crate::ObjectSetFilter::BlockedOnlyByThisCombat {
                                blocker: EffectRecipient::AttachedObject,
                            }],
                        },
                    ),
                },
            ],
        ),
        "trigger.attached_payment_attached_creature_attacks_or_blocks_payment",
        "trigger.attached_payment_attached_creature_combat_payment_or_destroy",
    )
}

fn attached_creature_trigger(event: TriggerEventKind) -> TriggerSpec {
    TriggerSpec {
        event,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: TriggerActivationCostFilter::Any,
        activation_kind_filter: TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::AttachedObject,
        resolution_payment: None,
        resolution_sacrifice: None,
    }
}

fn attached_payment_payment(cost: crate::ManaCostExpr) -> ResolutionPaymentSpec {
    ResolutionPaymentSpec {
        cost: ResolutionPaymentCostSpec::Fixed(cost),
        payer: TriggerPlayer::AbilityController,
        effect_on: ResolutionPaymentOutcome::Paid,
        repetition: ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: vec![EffectSpec::DestroyObject {
            recipient: EffectRecipient::Source,
            regeneration_allowed: true,
        }],
    }
}

pub(crate) fn upkeep_destroy_attachment_or_gain(
    amount: crate::NumberExpr,
) -> (AbilityAst, &'static str, &'static str) {
    let mode_choice = ModeChoiceSpec::choose_one(
        vec![
            ModeSpec {
                targets: Vec::new(),
                effects: vec![EffectSpec::DestroyObject {
                    recipient: EffectRecipient::AttachedObject,
                    regeneration_allowed: true,
                }],
                duration: None,
            },
            ModeSpec {
                targets: Vec::new(),
                effects: vec![EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                    amount,
                    recipient: EffectRecipient::AbilityController,
                })],
                duration: None,
            },
        ],
        ModeChoiceExtension {
            choose_on_resolution: false,
            commander_both: false,
            spree_costs: Vec::new(),
            awaken: None,
            cleave: None,
            overload: None,
            escalate: None,
            entwine: None,
        },
    );
    let effects = mode_choice.modes[0].effects.clone();
    let trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: Some(mode_choice),
            effects,
            duration: None,
        },
        "trigger.upkeep_choose_one",
        "trigger.upkeep_choose_one",
    )
}

pub(crate) fn destroy_equipment_host() -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.subject = TriggerSubject::AttachedObject;
    trigger.intervening_condition = Some(
        crate::TriggerConditionSpec::AttachedObjectHasRelatedPermanent {
            relation: crate::ObjectRelationKind::Attachment,
            permanent_type: crate::PermanentType::Creature,
        },
    );
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::DestroyRelatedObjects {
                selector: crate::RelatedObjectSetSelector {
                    subject: crate::EffectRecipient::Source,
                    relation: crate::ObjectRelationKind::Attachment,
                    filters: vec![crate::ObjectSetFilter::WithCardType(
                        crate::PermanentType::Creature,
                    )],
                },
                regeneration_allowed: true,
            }],
        ),
        "trigger.upkeep_attached_equipment_destroy_attached_creature",
        "trigger.attached_equipment_destroy_attached_creature",
    )
}

pub(crate) fn reveal_top_land_destroy_else_pump(
    power: i64,
    toughness: i64,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::AttachedController,
        SourceTapCondition::Any,
    );
    trigger.subject = TriggerSubject::AttachedObject;
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::LibraryTop(
                crate::LibraryTopAction::AttachedControllerLandBranch { power, toughness },
            )],
            duration: None,
        },
        "trigger.attached_controller_upkeep_reveal_top_land_destroy_else_pump",
        "trigger.attached_controller_upkeep_reveal_top_land_destroy_else_pump",
    )
}
